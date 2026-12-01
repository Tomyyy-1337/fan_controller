use core::array;
use core::sync::atomic::Ordering;

use embassy_futures::join::join;
use embassy_rp::{peripherals::USB, usb::Driver, Peri};
use embassy_usb::{
    driver::{Endpoint, EndpointIn, EndpointOut},
    Builder, Config as UsbConfig, EndpointOptions,
};
use postcard::experimental::max_size::MaxSize;
use static_cell::ConstStaticCell;

use fan_controller_api::{Command, ErrorKind, Response};

use crate::Irqs;

static CONFIG_DESCRIPTOR: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
static BOS_DESCRIPTOR: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
static MSOS_DESCRIPTOR: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
static CONTROL_BUF: ConstStaticCell<[u8; 64]> = ConstStaticCell::new([0; 64]);

fn handle_command(cmd: Command) -> Response {
    match cmd {
        Command::GetStatus => Response::Status {
            temp: array::from_fn(|f| crate::TEMP[f].load(Ordering::Relaxed)),
            duty: array::from_fn(|f| crate::DUTY[f].load(Ordering::Relaxed)),
            rpm: array::from_fn(|f| crate::FAN_RPM[f].load(Ordering::Relaxed)),
        },
        Command::SetFanRule { fan, .. } => {
            if (fan as usize) < crate::DUTY.len() {
                // Todo
                Response::Ack
            } else {
                Response::Error(ErrorKind::InvalidFan)
            }
        },
        Command::SetLEDRule { .. } => {
            // TODO
            Response::Ack
        }
    }
}

#[embassy_executor::task]
pub async fn usb_task(usb: Peri<'static, USB>) {
    let driver = Driver::new(usb, Irqs);

    // 0x1209 is pid.codes' test VID. Use your own PID for a real product.
    let mut config = UsbConfig::new(0x1209, 0x0001);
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

    // Vendor-specific class (0xFF), so no OS driver claims it.
    let mut func = builder.function(0xFF, 0, 0);
    let mut iface = func.interface();
    let mut alt = iface.alt_setting(0xFF, 0, 0, None);
    let mut read_ep = alt.endpoint_bulk_out(None, EndpointOptions::default());
    let mut write_ep = alt.endpoint_bulk_in(None, EndpointOptions::default());
    drop(func);

    let mut usb = builder.build();
    let usb_fut = usb.run();

    // Each postcard-encoded message is one USB transfer. The driver splits it into 64-byte
    // packets, and the host must end a message that is a multiple of 64 bytes with a zero-length packet.
    let io_fut = async {
        let mut buf = [0u8; Command::POSTCARD_MAX_SIZE];
        let mut reply = [0u8; Response::POSTCARD_MAX_SIZE];
        loop {
            read_ep.wait_enabled().await;
            while let Ok(n) = read_ep.read_transfer(&mut buf).await {
                let response = match postcard::from_bytes::<Command>(&buf[..n]) {
                    Ok(cmd) => handle_command(cmd),
                    Err(_) => Response::Error(ErrorKind::Decode),
                };
                let Ok(len) = postcard::to_slice(&response, &mut reply).map(|s| s.len()) else {
                    continue;
                };
                if write_ep.write_transfer(&reply[..len], true).await.is_err() {
                    break;
                }
            }
        }
    };

    join(usb_fut, io_fut).await;
}
