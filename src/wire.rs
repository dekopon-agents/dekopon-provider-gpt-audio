use crate::{error::Error, input::Description};
use dekopon_provider_sdk::provider::{Header, Request, method};
use serde_json::json;

pub enum Call<'a> {
    Generate(&'a Description),
    Get(&'a str),
}

impl Call<'_> {
    pub fn request(&self) -> Result<Request, Error> {
        let (name, arguments) = match self {
            Self::Generate(input) => {
                let mut args =
                    json!({"seconds":input.seconds,"caption":{"description":input.prompt}});
                if let Some(seed) = input.seed {
                    args["seed"] = seed.into();
                }
                ("sound.generate_audio", args)
            }
            Self::Get(task) => ("sound.get_audio_result", json!({"task_id":task})),
        };
        let body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": name, "arguments": arguments}
        })
        .to_string()
        .into_bytes();
        // Cedar cannot inspect streamed requests or JSON above 16 KiB.
        if body.len() > 16 * 1024 {
            return Err(Error::Input(
                "Shorten the prompt so the escaped request fits in 16 KiB.",
            ));
        }
        let headers = [
            ("content-type", "application/json"),
            ("accept", "application/json, text/event-stream"),
            ("x-openai-product-sku", "codex"),
        ]
        .into_iter()
        .map(|(name, value)| Header {
            name: name.into(),
            value: value.into(),
        })
        .collect();
        Ok(Request {
            method: method::POST.into(),
            uri: "https://chatgpt.com/backend-api/ps/mcp".into(),
            headers,
            body,
        })
    }

    pub fn failure(&self, error: Error) -> Error {
        match error {
            Error::Status(_)
            | Error::Service(_)
            | Error::Transport(_)
            | Error::TooLarge
            | Error::Invalid(_) => match self {
                Self::Generate(_) => Error::Lost(Box::new(error)),
                Self::Get(task) => error.collect(task),
            },
            Error::Input(_)
            | Error::BeforeSend(_)
            | Error::Stdin(_)
            | Error::Login
            | Error::Unavailable
            | Error::Quota
            | Error::Refused
            | Error::Rejected
            | Error::Lost(_)
            | Error::Collect { .. }
            | Error::Encode(_)
            | Error::Asset(_)
            | Error::Output(_) => error,
        }
    }
}
