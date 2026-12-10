use tokio::sync::{mpsc, watch};

use crate::poll_temps::SensorData;

pub async fn calculate_rpm(
    sensor_data_receiver: watch::Receiver<SensorData>,
    usb_command_sender: mpsc::UnboundedSender<fan_controller_api::usb_protocol::UsbCommand>
) {
    
}