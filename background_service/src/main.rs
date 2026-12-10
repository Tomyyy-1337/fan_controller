use fan_controller_api::app_protocol::{BackgroundServiceMessage, FanControlRule, FrontendMessage, SensorIndex};
use fan_controller_api::shared::LEDControlRule;
use fan_controller_api::usb_protocol::{StatusUpdateResponse, UsbCommand};
use std::future;
use std::sync::{Arc, Mutex};
use tokio::runtime::LocalOptions;
use tokio::sync::{mpsc, watch};

use crate::calculate_rpm::calculate_rpm;
use crate::handle_frontend_message::frontend_message_handler;
use crate::ipc_server::ipc_server;
use crate::poll_temps::SensorData;
use crate::pull_usb::poll_usb_device;

mod ipc_server;
mod pull_usb;
mod handle_frontend_message;
mod poll_temps;
mod calculate_rpm;

static FAN_RULES: Mutex<[FanControlRule; 8]> = Mutex::new([FanControlRule::Fixed(50); 8]);
static LED_RULES: Mutex<[LEDControlRule; 2]> = Mutex::new([LEDControlRule::Static { red: 100, green: 100, blue: 100 }; 2]);

fn main() -> std::io::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(2)
        .enable_all()
        .build_local(LocalOptions::default())?
        .block_on(async {
            let fan_rules = Arc::new(Mutex::new([FanControlRule::Fixed(50); 8]));
            let led_rules = Arc::new(Mutex::new([LEDControlRule::Static { red: 100, green: 100, blue: 100 }; 2]));

            // Channel for messages send from the Background Service to the Frontend over IPC
            let (ipc_background_service_message_sender, ipc_background_service_message_receiver) = mpsc::unbounded_channel::<BackgroundServiceMessage>();
            // Channel for messages send from the Frontend to the Background Service over IPC
            let (ipc_frontend_message_sender, ipc_frontend_message_receiver) = mpsc::unbounded_channel::<FrontendMessage>();
            // Channel for sending commands to the USB device
            let (usb_command_sender, usb_command_receiver) = mpsc::unbounded_channel::<UsbCommand>();
            // Channel for receiving status updates from the USB device
            let (usb_status_sender, usb_status_receiver) = watch::channel::<StatusUpdateResponse>(StatusUpdateResponse::default());
            // Channel for receiving sensor data from the temperature polling task
            let (sensor_data_sender, sensor_data_receiver) = watch::channel::<poll_temps::SensorData>(SensorData::Index(SensorIndex { devices: vec![] }));

            tokio::task::spawn_local(
                poll_temps::poll_temps(sensor_data_sender)
            );

            tokio::task::spawn_local(
                poll_usb_device(usb_command_receiver, usb_status_sender)
            );
            
            tokio::task::spawn_local(
                ipc_server(ipc_background_service_message_receiver, ipc_frontend_message_sender)
            );

            tokio::task::spawn_local(
                frontend_message_handler(ipc_frontend_message_receiver, usb_command_sender.clone())
            );

            tokio::task::spawn_local(
                calculate_rpm(sensor_data_receiver, usb_command_sender)
            );
            
            future::pending::<()>().await;
        });

    Ok(())
}