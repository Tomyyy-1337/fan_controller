use fan_controller_api::shared::{LEDControlRule, StatusUpdateResponse};
use tokio::io::{BufReader};
use tokio::sync::watch;
use fan_controller_api::app_protocol::{BackgroundServiceMessage, FanControlRule, FrontendMessage, SOCKET_NAME, receive_message, send_message};
use interprocess::local_socket::{GenericNamespaced, ListenerOptions, tokio::prelude::*};

// Handle incoming meassages from the ipc client
fn handle_message(
    command: FrontendMessage,
    fan_rules_sender: &watch::Sender<[FanControlRule; 8]>,
    led_rules_sender: &watch::Sender<[LEDControlRule; 2]>,
) {
    match command {
        FrontendMessage::SetFanControlRule{ fan, rule } => {
            fan_rules_sender.send_modify(|rules| {
                rules[fan as usize] = rule;
            });
        }
        FrontendMessage::SetLEDRule{ led, rule } => {
            led_rules_sender.send_modify(|rules| {
                rules[led as usize] = rule;
            });
        }
    }
}

// Accepts clients and streams every status update to each one.
// Only one connection is handled at a time.
pub async fn ipc_server(
    fan_rules_sender: watch::Sender<[FanControlRule; 8]>,
    led_rules_sender: watch::Sender<[LEDControlRule; 2]>,
    mut controler_status_receiver: watch::Receiver<StatusUpdateResponse>,
) {
    let name = SOCKET_NAME.to_ns_name::<GenericNamespaced>().unwrap();
    let listener = ListenerOptions::new().name(name).create_tokio().unwrap();
    loop {
        let stream = match listener.accept().await {
            Ok(stream) => stream,
            Err(_) => continue,
        };

        let (recv_half, mut send_half) = tokio::io::split(stream);
        let mut commands = BufReader::new(recv_half);
        let mut command_buf = Vec::new();

        // send current settings to the frontend client
        let fan_rules = *fan_rules_sender.borrow();
        let led_rules = *led_rules_sender.borrow();
        let message = BackgroundServiceMessage::CurrentSettings { fan_rules, led_rules };
        if send_message(&mut send_half, &message).await.is_err() {
            continue;
        }

        loop {
            tokio::select! {
                // Send status updates from the controller to the frontend clients.
                Ok(()) = controler_status_receiver.changed() => {
                    let status = controler_status_receiver.borrow().clone();
                    let message = BackgroundServiceMessage::ControllerStatusUpdate(status);
                    if send_message(&mut send_half, &message).await.is_err() {
                        break;
                    }
                },
                // Receive commands from the frontend clients.
                command = receive_message::<_, FrontendMessage>(&mut commands, &mut command_buf) => {
                    match command {
                        Ok(Some(command)) => handle_message(command, &fan_rules_sender, &led_rules_sender),
                        // Client closed its side, or sent a frame that could not be read.
                        Ok(None) | Err(_) => break,
                    }
                }
            }
        }
    }
}
