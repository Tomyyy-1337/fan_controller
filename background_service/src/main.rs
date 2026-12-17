use fan_controller_api::app_protocol::FanControlRule;
use fan_controller_api::shared::{Brightness, Color, FanDuty, LEDControlRule, StatusUpdateResponse};
use std::future;
use tokio::runtime::LocalOptions;
use tokio::sync::watch;

use crate::ipc_server::ipc_server;
use crate::pull_usb::poll_usb_device;

mod ipc_server;
mod pull_usb;

fn main() -> std::io::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(2)
        .enable_all()
        .build_local(LocalOptions::default())?
        .block_on(async {
            // Rules to calculate pwm duty for the fans
            let (fan_rules_sender, fan_rules_receiver) = watch::channel([FanControlRule::Fixed(50); 8]);
            
            let (fan_duty_sender, fan_duty_receiver) = watch::channel([
                FanDuty::new(u16::MAX / 8 * 2),
                FanDuty::new(u16::MAX / 8 * 2),
                FanDuty::new(u16::MAX / 8 * 3),
                FanDuty::new(u16::MAX / 8 * 4),
                FanDuty::new(u16::MAX / 8 * 5),
                FanDuty::new(u16::MAX / 8 * 6),
                FanDuty::new(u16::MAX / 8 * 7),
                FanDuty::new(u16::MAX),
            ]);

            // Rules to control the LED behavior
            let (led_rules_sender, led_rules_receiver) = watch::channel([LEDControlRule::Static { color: Color::rgb(100, 100, 100), brightness: Brightness::new(100) }; 2]);

            // Channel for the current status of the controller
            let (controler_status_sender, controler_status_receiver) = watch::channel(StatusUpdateResponse::default());

            tokio::task::spawn_local(
                poll_usb_device(fan_duty_receiver, led_rules_receiver, controler_status_sender)
            );
            
            tokio::task::spawn_local(
                ipc_server(fan_rules_sender,led_rules_sender, controler_status_receiver)
            );

            future::pending::<()>().await;
        });

    Ok(())
}