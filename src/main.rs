mod cmds;

use clap::Parser;
use log::{debug, error, info};
use sms_client::Client;
use sms_client::config::ClientConfig;
use sms_client::http::types::HttpOutgoingSmsMessage;
use sms_client::types::SmsStoredMessage;
use sms_client::ws::WebsocketMessage;

/// TODO: Parse from a TOML file
fn create_config() -> ClientConfig {
    ClientConfig::both(
        "https://sms-api.internal:3000",
        "wss://sms-api.internal:3000/ws",
    )
    .with_auth("test")
    .with_certificate("/home/ubuntu/sms-app/sms-api.internal.ca.crt")
    .expect("Certificate")
}

#[derive(Parser, Debug)]
#[command(name = "sms-app", about = "A CLI, over SMS!")]
enum Command {
    #[command(about = "Send a HTTP request and get it's response")]
    Http(cmds::http::HttpCommand),
}

async fn respond(message: SmsStoredMessage) -> Option<HttpOutgoingSmsMessage> {
    let content = &message.message_content;
    if !content.starts_with("!") {
        return None;
    }

    // Parse message content.
    let phone_number = &message.phone_number;
    let cmd = match Command::try_parse_from(
        std::iter::once("sms-app").chain(
            content
                .strip_prefix("!")
                .unwrap_or(content)
                .split_whitespace(),
        ),
    ) {
        Ok(cmd) => cmd,
        Err(e) => {
            return Some(HttpOutgoingSmsMessage::simple_message(
                phone_number,
                e.to_string(),
            ));
        }
    };

    // Match command(s).
    debug!("{cmd:?}");
    let result = match cmd {
        Command::Http(args) => cmds::http::respond(args, &message).await,
    };
    match result {
        Ok(reply) => Some(reply),
        Err(e) => Some(HttpOutgoingSmsMessage::simple_message(
            phone_number,
            e.to_string(),
        )),
    }
}

#[tokio::main]
async fn main() {
    env_logger::init();

    let client = Client::new(create_config()).expect("Client");
    client
        .on_message(move |message, client| {
            debug!("message: {message:?}");

            // Receive text messages.
            let sms = match message {
                WebsocketMessage::IncomingMessage(sms) => sms,
                // WebsocketMessage::OutgoingMessage(sms) => sms, TESTING ONLY
                _ => return,
            };
            if sms.phone_number.is_empty() {
                return;
            }

            // Get and send response.
            tokio::spawn(async move {
                if let Some(outgoing) = respond(sms).await {
                    debug!("outgoing: {outgoing:?}");

                    match client.http_arc().unwrap().send_sms(&outgoing).await {
                        Ok(success) => info!(
                            "Sent SMS message #{} (ref: {})",
                            success.message_id, success.reference_id
                        ),
                        Err(_) => error!("Failed to send incoming message"),
                    }
                }
            });
        })
        .await
        .expect("OnMessage");

    info!("Starting websocket");
    client
        .start_blocking_websocket()
        .await
        .expect("StartBlockingWebsocket");
}
