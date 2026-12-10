use fan_controller_api::shared::{Amps, RPM, Temperature, Volts};
use fan_controller_api::usb_protocol::{StatusUpdateResponse, UsbCommand};
use tokio::sync::{mpsc, watch};
use std::time::Duration;

// Publishes a status update every second to every connected client.
pub async fn poll_usb_device(
    usb_command_receiver: mpsc::UnboundedReceiver<UsbCommand>,
    ipc_background_service_message_sender: watch::Sender<StatusUpdateResponse>
) {
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        interval.tick().await;

        let status = StatusUpdateResponse {
            fan_rpm: [RPM::new(0); 8],
            case_temps: [Temperature::new_celsius(25.0); 2],
            voltage: Volts::from_volts(12.0),
            current: Amps::from_amps(0.0),
        };

        let _ = ipc_background_service_message_sender.send(status);
    }
}