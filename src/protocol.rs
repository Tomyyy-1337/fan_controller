use postcard::experimental::max_size::MaxSize;
use serde::{Deserialize, Serialize};


/// Messages sent from the PC to the fan controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum Command {
    GetStatus,
    SetFanRule { fan: Fan, rule: FanControlRule },
    SetLEDRule { led: LED, rule: LEDControlRule },
}

/// Messages sent from the fan controller to the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum Response {
    Ack,
    Status { duty: [u8; 8], rpm: [u32; 8], temp: [u32; 2] },
    Error(ErrorKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum ErrorKind {
    Decode,
    InvalidFan,
    InvalidSensor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum Fan {
    Fan0,
    Fan1,
    Fan2,
    Fan3,
    Fan4,
    Fan5,
    Fan6,
    Fan7,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum LED {
    LED0,
    LED1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum FanControlRule {
    Fixed(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize)]
pub enum LEDControlRule {
    Static{
        red: u8,
        green: u8,
        blue: u8,
    },
    Rainbow{
        speed: u8,
        width: u8,
        brightness: u8,
    }
}
