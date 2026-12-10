#![cfg_attr(not(feature = "app_protocol"), no_std)]

pub mod shared;

#[cfg(feature = "usb_protocol")]
pub mod usb_protocol;

#[cfg(all(feature = "app_protocol"))]
pub mod app_protocol;