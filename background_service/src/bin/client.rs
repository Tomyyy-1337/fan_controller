use fan_controller_api::app_protocol::{BackgroundServiceMessage, FanControlRule, FrontendMessage, SOCKET_NAME, receive_message, send_message};
use fan_controller_api::shared::{Fan};
use interprocess::local_socket::{ConnectOptions, GenericNamespaced, tokio::prelude::*};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::runtime::LocalOptions;

fn main() -> std::io::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build_local(LocalOptions::default())?
        .block_on(async {
            let name = SOCKET_NAME.to_ns_name::<GenericNamespaced>()?;
            let stream = ConnectOptions::new().name(name).connect_tokio().await?;
            let (ipc_recv_half, mut ipc_send_half) = tokio::io::split(stream);
            let mut server_reader = BufReader::new(ipc_recv_half);
            let mut server_buf = Vec::new();
            let mut stdin_lines = BufReader::new(tokio::io::stdin()).lines();
            
            loop {
                tokio::select! {
                    message = receive_message::<_, BackgroundServiceMessage>(&mut server_reader, &mut server_buf) => match message? {
                        Some(message) => println!("received: {message:?}"),
                        None => break,
                    },
                    input = stdin_lines.next_line() => match input? {
                        Some(_line) => {
                            let message = send_demo();
                            send_message(&mut ipc_send_half, &message).await?;
                        },
                        None => break,
                    },
                }
            }

            Ok(())
        })
}

fn send_demo() -> FrontendMessage {
    FrontendMessage::SetFanControlRule { fan: Fan::Fan0, rule: FanControlRule::Fixed(50) }
}