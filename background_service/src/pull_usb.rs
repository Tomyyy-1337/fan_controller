use std::future::Future;
use std::time::Duration;

use fan_controller_api::shared::{FanDuty, LEDControlRule, StatusUpdateResponse};
use fan_controller_api::usb_protocol::{self, UsbCommand, UsbResponse};
use nusb::descriptors::TransferType;
use nusb::transfer::{Buffer, Bulk, Direction, In, Out};
use nusb::{Endpoint, Interface};
use postcard::experimental::max_size::MaxSize;
use tokio::sync::watch;

const VENDOR_CLASS: u8 = 0xFF;
const POLL_INTERVAL: Duration = Duration::from_secs(1);
const RECONNECT_INTERVAL: Duration = Duration::from_secs(1);
const RESPONSE_TIMEOUT: Duration = Duration::from_millis(500);
// COBS adds a code byte and a 0x00 terminator to the largest message.
const RESPONSE_BUFFER_LEN: usize = UsbResponse::POSTCARD_MAX_SIZE + 2;

/// Polls status once per interval and forwards queued commands. Returns when the link fails.
async fn run_session(
    link: &mut UsbLink,
    fan_duty_receiver: &mut watch::Receiver<[FanDuty; 8]>,
    led_rules_receiver: &mut watch::Receiver<[LEDControlRule; 2]>,
    controler_status_sender: &mut watch::Sender<StatusUpdateResponse>,
) -> USBError {
    let mut interval = tokio::time::interval(POLL_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    // Mark the receivers as changed initially to trigger sending the current values to the device.
    fan_duty_receiver.mark_changed();
    led_rules_receiver.mark_changed();

    loop {
        // Send Request to USB device
        let result = tokio::select! {
            // Polls the device for status updates
            _ = interval.tick() => {
                link.transact(&UsbCommand::RequestStatus).await
            } 
            // Sends fan duty updates to the device on change
            Ok(()) = fan_duty_receiver.changed() => {
                let fan_duty = *fan_duty_receiver.borrow();
                link.transact(&UsbCommand::SetFanDuty { fan_duty }).await
            }
            // Sends LED control rules to the device on change
            Ok(()) = led_rules_receiver.changed() => {
                let rules = *led_rules_receiver.borrow();
                link.transact(&UsbCommand::SetLEDRules { rules }).await
            }
        };

        // Handle the result of the USB transaction
        match result {
            Ok(UsbResponse::StatusUpdate(status)) => {
                println!("Received status update from device: {status:?}");
                let _ = controler_status_sender.send(status);
            }
            Ok(UsbResponse::Ack) => {}
            Ok(UsbResponse::Error(error)) => eprintln!("device rejected command: {error:?}"),
            Err(USBError::Codec(error)) => eprintln!("invalid response from device: {error:?}"),
            Err(error) => return error,
        }
    }
}

/// Keeps the USB device connected, publishing a status update every second and forwarding commands to the device.
pub async fn poll_usb_device(
    mut fan_duty_receiver: watch::Receiver<[FanDuty; 8]>,
    mut led_rules_receiver: watch::Receiver<[LEDControlRule; 2]>,
    mut controler_status_sender: watch::Sender<StatusUpdateResponse>
) {
    loop {
        let mut link = connect().await;
        let error = run_session(&mut link, &mut fan_duty_receiver, &mut led_rules_receiver, &mut controler_status_sender).await;
        eprintln!("USB connection lost: {error:?}");
    }
}

/// Waits until the device is attached. Commands queued while it was unavailable are discarded.
async fn connect() -> UsbLink {
    loop {
        println!("Attempting to connect to USB device...");
        match UsbLink::open().await {
            Ok(Some(link)) => {
                println!("Successfully connected to USB device.");
                return link;
            }
            Ok(None) => {
                println!("USB device not found, retrying...");
            }
            Err(error) => eprintln!("USB open failed: {error}"),
        }
        tokio::time::sleep(RECONNECT_INTERVAL).await;
    }
}

#[derive(Debug)]
enum USBError {
    Transfer,
    Timeout,
    Codec(postcard::Error),
}

struct UsbLink {
    _interface: Interface,
    command_out: Endpoint<Bulk, Out>,
    response_in: Endpoint<Bulk, In>,
    response_len: usize,
}

impl UsbLink {
    /// Returns `Ok(None)` if the device is not attached.
    async fn open() -> Result<Option<Self>, String> {
        let mut devices = nusb::list_devices().await.map_err(|e| format!("{e:?}"))?;
        let Some(info) = devices.find(|d| d.vendor_id() == usb_protocol::VENDOR_ID && d.product_id() == usb_protocol::PRODUCT_ID) else {
            return Ok(None);
        };

        let interface_number = info
            .interfaces()
            .find(|i| i.class() == VENDOR_CLASS)
            .map(|i| i.interface_number())
            .ok_or("vendor interface not found")?;

        let device = info.open().await.map_err(|e| format!("{e:?}"))?;
        let interface = device
            .claim_interface(interface_number)
            .await
            .map_err(|e| format!("{e:?}"))?;

        let (out_address, in_address) = {
            let descriptor = interface.descriptor().ok_or("interface descriptor not found")?;
            let mut out_address = None;
            let mut in_address = None;
            for ep in descriptor.endpoints().filter(|ep| ep.transfer_type() == TransferType::Bulk) {
                match ep.direction() {
                    Direction::Out => out_address = Some(ep.address()),
                    Direction::In => in_address = Some(ep.address()),
                }
            }
            match (out_address, in_address) {
                (Some(out), Some(in_)) => (out, in_),
                _ => return Err("bulk endpoints not found".into()),
            }
        };

        let command_out = interface
            .endpoint::<Bulk, Out>(out_address)
            .map_err(|e| format!("{e:?}"))?;
        let response_in = interface
            .endpoint::<Bulk, In>(in_address)
            .map_err(|e| format!("{e:?}"))?;
        let response_len = RESPONSE_BUFFER_LEN.next_multiple_of(response_in.max_packet_size());

        Ok(Some(Self {
            _interface: interface,
            command_out,
            response_in,
            response_len,
        }))
    }

    async fn transact(&mut self, command: &UsbCommand) -> Result<UsbResponse, USBError> {
        let frame = postcard::to_allocvec_cobs(command).map_err(USBError::Codec)?;

        let mut buffer = Buffer::new(frame.len());
        buffer.extend_from_slice(&frame);
        self.command_out.submit(buffer);
        // The firmware only ends a message that is a multiple of the packet size when it sees a zero-length packet.
        if needs_zero_length_packet(frame.len(), self.command_out.max_packet_size()) {
            self.command_out.submit(Buffer::new(0));
        }
        while self.command_out.pending() > 0 {
            let completion = with_timeout(self.command_out.next_complete()).await?;
            completion.into_result().map_err(|_| USBError::Transfer)?;
        }

        self.response_in.submit(Buffer::new(self.response_len));
        let completion = with_timeout(self.response_in.next_complete()).await?;
        let buffer = completion.into_result().map_err(|_| USBError::Transfer)?;
        postcard::from_bytes_cobs(&mut buffer.into_vec()).map_err(USBError::Codec)
    }
}

fn needs_zero_length_packet(len: usize, packet_size: usize) -> bool {
    len != 0 && len % packet_size == 0
}

async fn with_timeout<F: Future>(future: F) -> Result<F::Output, USBError> {
    tokio::time::timeout(RESPONSE_TIMEOUT, future)
        .await
        .map_err(|_| USBError::Timeout)
}

