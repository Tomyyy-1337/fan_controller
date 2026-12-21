use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use std::io;
use serde::de::DeserializeOwned;
use crate::shared::{Fan, LED, LEDControlRule, RPM, StatusUpdateResponse, Temperature};

/// Messages sent from the background service to the frontend (GUI) 
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackgroundServiceMessage {
    /// Current status of the fan controller (Fan rpm, case temperature, voltage and current draw)
    ControllerStatusUpdate(StatusUpdateResponse),
    /// Current RPM values of the fans
    FanRPMUpdate([RPM; 8]),
    /// List of avaliable sensors on the PC and their names and indexed
    PcSensorIndex(SensorIndex),
    /// Current values of the sensors on the PC in dense format
    PcStatusUpdate(SensorValues),
    // current settings of the fans and LEDs
    CurrentSettings { fan_rules: [FanControlRule; 8], led_rules: [LEDControlRule; 2] },
}

/// Messages sent from the frontend (GUI) to the background service
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrontendMessage {
    /// Set the control rule for a specific fan
    SetFanControlRule { 
        fan: Fan, 
        rule: FanControlRule 
    },
    /// Set the control rule for a specific LED
    SetLEDRule { 
        led: LED, 
        rule: LEDControlRule 
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SensorIndex {
    pub version: u32,
    pub devices: Vec<Device>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SensorValues {
    pub version: u32,
    pub temps: Vec<Temperature>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    pub sensors: Vec<Sensor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sensor {
    pub id: usize,
    pub name: String,
    pub temperature: Temperature,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FanControlRule {
    Fixed(u8),
}

pub const SOCKET_NAME: &str = "fan_controller_background.sock";

// Each message is COBS-encoded by postcard and ends with a 0x00 byte.
pub async fn send_message<W, T>(writer: &mut W, message: &T) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let frame = postcard::to_allocvec_cobs(message).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, format!("encode failed: {err:?}")))?;
    writer.write_all(&frame).await
}

// Returns Ok(None) when the peer has closed the connection. `buf` keeps partial
// frames between calls, so this is safe to use inside `tokio::select!`.
pub async fn receive_message<R, T>(reader: &mut BufReader<R>, buf: &mut Vec<u8>) -> io::Result<Option<T>>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    if reader.read_until(0, buf).await? == 0 {
        return Ok(None);
    }
    let decoded = postcard::from_bytes_cobs(buf.as_mut_slice());
    buf.clear();
    decoded.map(Some).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, format!("decode failed: {err:?}")))
}
