use fan_controller_api::app_protocol::{SensorIndex, SensorValues};
use tokio::sync::watch;

pub async fn poll_temps(
    sensor_data_sender: watch::Sender<SensorData> 
) {
    

    
}

pub enum SensorData {
    Index(SensorIndex),
    Values(SensorValues),
}
    