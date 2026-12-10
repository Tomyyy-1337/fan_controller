use fan_controller_api::app_protocol::FrontendMessage;
use tokio::sync::mpsc;

pub async fn frontend_message_handler(
    mut ipc_frontend_message_receiver: mpsc::UnboundedReceiver<FrontendMessage>,
    _usb_command_sender: mpsc::UnboundedSender<fan_controller_api::usb_protocol::UsbCommand>,
) {
    while let Some(_message) = ipc_frontend_message_receiver.recv().await {
        
    }
}