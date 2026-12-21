use core::sync::atomic::Ordering;

use embassy_futures::join::join;
use embassy_rp::{peripherals::USB, usb::Driver, Peri};
use embassy_usb::{
    driver::{Endpoint, EndpointIn, EndpointOut},
    msos::{self, windows_version},
    Builder, Config as UsbConfig, EndpointOptions,
};
use fan_controller_api::{shared::{Amps, RPM, StatusUpdateResponse, Temperature, Volts}, usb_protocol::{self, UsbCommand, UsbResponse}};
use postcard::experimental::max_size::MaxSize;
use static_cell::ConstStaticCell;

use crate::Irqs;

static CONFIG_DESCRIPTOR: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
static BOS_DESCRIPTOR: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
static MSOS_DESCRIPTOR: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
static CONTROL_BUF: ConstStaticCell<[u8; 64]> = ConstStaticCell::new([0; 64]);

// Lets Windows bind WinUSB to the vendor interface without a manual driver install.
const MS_OS_VENDOR_CODE: u8 = 0x02;
// Randomly generated GUID that the desktop client uses to locate the device interface.
const DEVICE_INTERFACE_GUIDS: &[&str] = &["{8F64D37F-759F-41A8-A9BE-AE7973FA46DB}"];

fn handle_command(cmd: UsbCommand) -> UsbResponse {
    match cmd {
        UsbCommand::RequestStatus => {
            UsbResponse::StatusUpdate(StatusUpdateResponse { 
                fan_rpm: crate::FAN_RPM
                    .each_ref()
                    .map(|rpm| RPM::new(rpm.load(Ordering::Relaxed))),
                case_temps: crate::TEMP_mC
                    .each_ref()
                    .map(|temp| Temperature::from_milli_celsius(temp.load(Ordering::Relaxed))),
                voltage: Volts::from_millivolts(crate::FAN_VOLTAGE_mV.load(core::sync::atomic::Ordering::Relaxed)),
                current: Amps::from_milliamps(crate::FAN_CURRENT_mA.load(core::sync::atomic::Ordering::Relaxed)) 
            })
        },
        UsbCommand::SetFanDuty { fan_duty } => {
            crate::FAN_DUTY.sender().send(fan_duty);
            UsbResponse::Ack
        }
        UsbCommand::SetLEDRules { rules } => {
            crate::LED_RULES_0.sender().send(rules[0]);
            crate::LED_RULES_1.sender().send(rules[1]);
            UsbResponse::Ack
        }
    }
}

#[embassy_executor::task]
pub async fn usb_task(usb: Peri<'static, USB>) {
    let driver = Driver::new(usb, Irqs);

    // 0x1209 is pid.codes' test VID. Use your own PID for a real product.
    let mut config = UsbConfig::new(usb_protocol::VENDOR_ID, usb_protocol::PRODUCT_ID);
    config.manufacturer = Some("Tom Passberg");
    config.product = Some("Fan Controller");
    config.serial_number = Some("0001");
    config.max_power = 100;
    config.max_packet_size_0 = 64;

    let mut builder = Builder::new(
        driver,
        config,
        CONFIG_DESCRIPTOR.take(),
        BOS_DESCRIPTOR.take(),
        MSOS_DESCRIPTOR.take(),
        CONTROL_BUF.take()
    );

    builder.msos_descriptor(windows_version::WIN8_1, MS_OS_VENDOR_CODE);
    builder.msos_feature(msos::CompatibleIdFeatureDescriptor::new("WINUSB", ""));
    builder.msos_feature(msos::RegistryPropertyFeatureDescriptor::new(
        "DeviceInterfaceGUIDs",
        msos::PropertyData::RegMultiSz(DEVICE_INTERFACE_GUIDS),
    ));

    // Vendor-specific class (0xFF), accessed by the host through WinUSB.
    let (mut read_ep, mut write_ep) = {
        let mut func = builder.function(0xFF, 0, 0);
        let mut iface = func.interface();
        let mut alt = iface.alt_setting(0xFF, 0, 0, None);
        let read_ep = alt.endpoint_bulk_out(None, EndpointOptions::default());
        let write_ep = alt.endpoint_bulk_in(None, EndpointOptions::default());
        (read_ep, write_ep)
    };

    let mut usb = builder.build();
    let usb_fut = usb.run();

    // Each postcard-encoded message is one USB transfer. The driver splits it into 64-byte
    // packets, and the host must end a message that is a multiple of 64 bytes with a zero-length packet.
    let io_fut = async {
        // COBS adds a code byte and a 0x00 terminator to the largest message.
        const IO_BUF_SIZE: usize = {
            let cmd = UsbCommand::POSTCARD_MAX_SIZE;
            let resp = UsbResponse::POSTCARD_MAX_SIZE;
            (if cmd > resp { cmd } else { resp }) + 2
        };
        let mut io_buffer = [0u8; IO_BUF_SIZE];
        loop {
            read_ep.wait_enabled().await;
            while let Ok(n) = read_ep.read_transfer(&mut io_buffer).await {
                let response = match postcard::from_bytes_cobs::<UsbCommand>(&mut io_buffer[..n]) {
                    Ok(cmd) => handle_command(cmd),
                    Err(_) => UsbResponse::Error(fan_controller_api::usb_protocol::ErrorKind::Decode),
                };
                let Ok(len) = postcard::to_slice_cobs(&response, &mut io_buffer).map(|s| s.len()) else {
                    continue;
                };
                if write_ep.write_transfer(&io_buffer[..len], true).await.is_err() {
                    break;
                }
            }
        }
    };

    join(usb_fut, io_fut).await;
}
