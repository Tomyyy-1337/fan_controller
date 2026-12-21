use std::thread;
use std::time::Duration;

use fan_controller_api::app_protocol::{
    BackgroundServiceMessage, FrontendMessage, SOCKET_NAME, receive_message, send_message,
};
use interprocess::local_socket::{ConnectOptions, GenericNamespaced, tokio::Stream, tokio::prelude::*};
use tokio::io::{BufReader, ReadHalf, WriteHalf};
use tokio::runtime::Builder;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

const RECONNECT_DELAY: Duration = Duration::from_secs(1);

// Events from the background service. `Connected` is sent after every (re)connect and
// `Disconnected` when an established connection breaks.
pub enum LinkEvent {
    Connected,
    Disconnected,
    Message(BackgroundServiceMessage),
}

// Starts the connection thread. Commands sent on the returned sender are forwarded
// to the background service while connected; events arrive on the returned receiver.
pub fn start() -> (UnboundedSender<FrontendMessage>, UnboundedReceiver<LinkEvent>) {
    let (command_tx, command_rx) = mpsc::unbounded_channel();
    let (event_tx, event_rx) = mpsc::unbounded_channel();

    thread::Builder::new()
        .name("background-link".to_owned())
        .spawn(move || {
            Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("failed to build tokio runtime for background link")
                .block_on(run(command_rx, event_tx));
        })
        .expect("failed to spawn background link thread");

    (command_tx, event_rx)
}

// Keeps a connection to the background service open, reconnecting when it is unavailable.
async fn run(mut commands: UnboundedReceiver<FrontendMessage>, events: UnboundedSender<LinkEvent>) {
    let Ok(name) = SOCKET_NAME.to_ns_name::<GenericNamespaced>() else {
        return;
    };

    loop {
        if let Ok(stream) = ConnectOptions::new().name(name.clone()).connect_tokio().await {
            if !serve(stream, &mut commands, &events).await {
                return;
            }
            if events.send(LinkEvent::Disconnected).is_err() {
                return;
            }
        }
        tokio::time::sleep(RECONNECT_DELAY).await;
    }
}

// Runs one connection until it breaks. Returns false when the app has shut down.
async fn serve(
    stream: Stream,
    commands: &mut UnboundedReceiver<FrontendMessage>,
    events: &UnboundedSender<LinkEvent>,
) -> bool {
    let (recv_half, mut send_half): (ReadHalf<Stream>, WriteHalf<Stream>) = tokio::io::split(stream);
    let mut reader = BufReader::new(recv_half);
    let mut buf = Vec::new();

    if events.send(LinkEvent::Connected).is_err() {
        return false;
    }

    loop {
        tokio::select! {
            command = commands.recv() => match command {
                Some(command) => {
                    if send_message(&mut send_half, &command).await.is_err() {
                        return true;
                    }
                }
                None => return false,
            },
            message = receive_message::<_, BackgroundServiceMessage>(&mut reader, &mut buf) => match message {
                Ok(Some(message)) => {
                    if events.send(LinkEvent::Message(message)).is_err() {
                        return false;
                    }
                }
                // The service closed the connection or sent an unreadable frame.
                Ok(None) | Err(_) => return true,
            },
        }
    }
}
