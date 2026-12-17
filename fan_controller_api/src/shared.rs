use postcard::experimental::max_size::MaxSize;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize, Default)]
pub struct Volts {
    value: u32,
}

impl Volts {
    pub fn from_volts(value: f32) -> Self {
        Self { value: (value * 1000.0) as u32 }
    }

    pub fn volts(&self) -> f32 {
        self.value as f32 / 1000.0
    }

    pub fn millivolts(&self) -> u32 {
        self.value
    }

    pub fn from_millivolts(value: u32) -> Self {
        Self { value }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize, Default)]
pub struct Amps {
    value: u32,
}

impl Amps {
    pub fn from_amps(value: f32) -> Self {
        Self { value: (value * 1000.0) as u32 }
    }

    pub fn amps(&self) -> f32 {
        self.value as f32 / 1000.0
    }

    pub fn milliamps(&self) -> u32 {
        self.value
    }

    pub fn from_milliamps(value: u32) -> Self {
        Self { value }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize, Default)]
pub struct Watts {
    value: u32,
}

impl Watts {
    pub fn from_watts(value: f32) -> Self {
        Self { value: (value * 1000.0) as u32 }
    }

    pub fn watts(&self) -> f32 {
        self.value as f32 / 1000.0
    }

    pub fn milliwatts(&self) -> u32 {
        self.value
    }

    pub fn from_milliwatts(value: u32) -> Self {
        Self { value }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize, Default)]
pub struct RPM {
    value: u32,
}

impl RPM {
    // Creates a new RPM instance with the given value.
    pub fn new(value: u32) -> Self {
        Self { value }
    }

    // Returns the raw RPM value.
    pub fn value(&self) -> u32 {
        self.value
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize, Default)]
pub struct Temperature {
    value: u16,
}

impl Temperature {
    // Creates a new Temperature instance from a value in degrees Celsius.
    pub fn new_celsius(value: f32) -> Self {
        Self { value: (value * 100.0) as u16 }
    }

    pub fn from_milli_celsius(value: u32) -> Self {
        Self { value: (value / 10) as u16 }
    }

    // Returns the raw temperature value in hundredths of a degree Celsius.
    pub fn value(&self) -> u16 {
        self.value
    }

    // Returns the temperature value in degrees Celsius as a floating-point number.
    pub fn celsius(&self) -> f32 {
        self.value as f32 / 100.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize, Default)]
pub struct FanDuty {
    duty: u16,
}

impl FanDuty {
    pub const fn new(duty: u16) -> Self {
        Self { duty }
    }

    pub fn duty(&self) -> u16 {
        self.duty
    }

    pub fn from_percentage(percentage: u16) -> Self {
        Self {
            duty: (u16::MAX as u32 * (percentage as u32) / 100) as u16,
        }
    }

    // // Values from 0 to 100 are converted to the corresponding duty cycle.
    // pub fn from_percentage(percentage: f32) -> Self {
    //     Self {
    //         duty: (u16::MAX as f32 * (percentage / 100.0)) as u16,
    //     }
    // }

    // Returns the duty cycle as a percentage from 0 to 100.
    pub fn percentage(&self) -> f32 {
        self.duty as f32 / u16::MAX as f32 * 100.0
    }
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
pub enum LEDControlRule {
    Off,
    Static{
        color: Color,
        brightness: Brightness,
    },
    /// Rainbow lighting effect with configurable speed, width, and brightness.
    /// `speed` controls how fast the rainbow effect moves.
    /// `step` controls the step size between adjacent LEDs in the rainbow effect.
    /// `update_frequency_ms` controls how often the LED colors are updated in milliseconds.
    Rainbow{
        speed: u8,
        step: u8,
        brightness: Brightness,
        update_frequency_ms: u16
    }
}

/// Represents an RGB color with red, green, and blue components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize, Default)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Color {
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    pub fn scale(&self, brightness: Brightness) -> Self {
        let b = brightness.value as u16;
        Self {
            red: ((self.red as u16 * b) / 255) as u8,
            green: ((self.green as u16 * b) / 255) as u8,
            blue: ((self.blue as u16 * b) / 255) as u8,
        }
    }

    pub fn to_u32(&self) -> u32 {
        ((self.green as u32) << 24) | ((self.red as u32) << 16) | ((self.blue as u32) << 8)
    }
}

/// Brightness from 0 to 255
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize, Default)]
pub struct Brightness {
    pub value: u8,
}

impl Brightness {
    pub const fn new(value: u8) -> Self {
        Self { value }
    }
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, MaxSize, Default)]
pub struct StatusUpdateResponse {
    pub fan_rpm: [RPM; 8],
    pub case_temps: [Temperature; 2],
    pub voltage: Volts,
    pub current: Amps,
}
