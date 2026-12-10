use postcard::experimental::max_size::MaxSize;
use serde::{Deserialize, Serialize};

use crate::shared::{Amps, FanDuty, LED, LEDControlRule, RPM, Temperature, Volts};

/// Messages sent from the PC to the fan controller.
/// 
/// Rule versions are used to ensure that rules are only applied to temperature readings corresponding to the same version
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum UsbCommand {
    RequestStatus,
    SetFanDuty {
        fan_duty: [FanDuty; 8],
    },
    SetLEDRule {
        led: LED,
        rule: LEDControlRule,
    }
}

/// Messages sent from the fan controller to the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum UsbResponse {
    Ack,
    StatusUpdate(StatusUpdateResponse),
    Error(ErrorKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize, Default)]
pub struct StatusUpdateResponse {
    pub fan_rpm: [RPM; 8],
    pub case_temps: [Temperature; 2],
    pub voltage: Volts,
    pub current: Amps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum ErrorKind {
    Decode,
    InvalidFan,
    InvalidSensor,
}
