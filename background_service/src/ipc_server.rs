use tokio::io::{BufReader};
use tokio::sync::mpsc;
use fan_controller_api::app_protocol::{BackgroundServiceMessage, FrontendMessage, SOCKET_NAME, receive_message, send_message};
use interprocess::local_socket::{GenericNamespaced, ListenerOptions, tokio::prelude::*};

// Accepts clients and streams every status update to each one.
pub async fn ipc_server(
    mut ipc_background_service_message_receiver: mpsc::UnboundedReceiver<BackgroundServiceMessage>,
    ipc_frontend_message_sender: mpsc::UnboundedSender<FrontendMessage>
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

        loop {
            tokio::select! {
                sensor_reading = ipc_background_service_message_receiver.recv() => {
                    match sensor_reading {
                        Some(status) => {
                            if send_message(&mut send_half, &status).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    }
                },
                command = receive_message::<_, FrontendMessage>(&mut commands, &mut command_buf) => {
                    match command {
                        Ok(Some(command)) => {
                            let _ = ipc_frontend_message_sender.send(command);
                        },
                        // Client closed its side, or sent a frame that could not be read.
                        Ok(None) | Err(_) => break,
                    }
                }
            }
        }
    }
}
