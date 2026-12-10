use postcard::experimental::max_size::MaxSize;
use serde::{Deserialize, Serialize};

use crate::shared::{FanDuty, LEDControlRule, StatusUpdateResponse};

pub const VENDOR_ID: u16 = 0x1209;
pub const PRODUCT_ID: u16 = 0x0001;

/// Messages sent from the PC to the fan controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum UsbCommand {
    RequestStatus,
    SetFanDuty {
        fan_duty: [FanDuty; 8],
    },
    SetLEDRules {
        rules: [LEDControlRule; 2]
    }
}

/// Messages sent from the fan controller to the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum UsbResponse {
    Ack,
    StatusUpdate(StatusUpdateResponse),
    Error(ErrorKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum ErrorKind {
    Decode,
    InvalidFan,
    InvalidSensor,
}
