use clap::Args;
use lazy_static::lazy_static;
use reqwest::{Client, Method, RequestBuilder, Response};
use sms_client::http::types::HttpOutgoingSmsMessage;
use sms_client::types::SmsStoredMessage;
use std::str::FromStr;

lazy_static! {
    static ref HTTP_CLIENT: Client = Client::new();
}

#[derive(Args, Debug)]
pub struct HttpCommand {
    method: String,
    url: String,

    #[arg(short, long)]
    body: Option<String>,

    // K: V format
    #[arg(short = 'H', long)]
    header: Vec<String>,

    #[arg(short, long)]
    verbose: bool,
}
impl HttpCommand {
    fn into_request(self, client: &Client) -> Result<RequestBuilder, &str> {
        let method =
            Method::from_str(&self.method.to_uppercase()).map_err(|_| "Invalid method!")?;

        // Base
        let mut request = client.request(method, &self.url);
        if let Some(body) = self.body {
            request = request.body(body);
        }

        // Headers
        for header in self.header {
            let (key, value) = header.split_once(':').ok_or("Invalid header format!")?;
            request = request.header(key.trim(), value.trim());
        }

        Ok(request)
    }
}

async fn response_to_string(response: Response) -> String {
    let mut result = String::new();

    // Status line
    result.push_str(&format!(
        "HTTP {} {}\n",
        response.status().as_u16(),
        response.status().canonical_reason().unwrap_or("")
    ));

    // Headers
    for (name, value) in response.headers() {
        result.push_str(&format!(
            "{}: {}\n",
            name,
            value.to_str().unwrap_or("<binary>")
        ));
    }

    // Body
    if response.content_length().is_some_and(|x| x < 260) {
        result.push('\n');
        match response.text().await {
            Ok(body) => result.push_str(&body),
            Err(e) => result.push_str(&format!("<error reading body: {e}>")),
        }
    }

    result
}

pub async fn respond(
    cmd: HttpCommand,
    message: &SmsStoredMessage,
) -> Result<HttpOutgoingSmsMessage, String> {
    // Build into a request
    let request = match cmd.into_request(&HTTP_CLIENT) {
        Ok(request) => request,
        Err(e) => return Err(e.to_string()),
    };

    // Send request
    let response = match request.send().await {
        Ok(response) => response,
        Err(e) => return Err(format!("Request failed: {e:?}")),
    };

    // Create reply
    let content = response_to_string(response).await;
    Ok(HttpOutgoingSmsMessage::simple_message(
        message.phone_number.clone(),
        content,
    ))
}
