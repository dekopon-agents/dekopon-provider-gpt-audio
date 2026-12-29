use crate::{
    Generate, Speak,
    audio::Format,
    error::Error,
    input::{Description, Speech, Task},
};
use dekopon_provider_sdk::provider::{Capability, Header, Request, method};
use serde_json::json;

pub enum Call<'a> {
    Generate(&'a Description),
    Get(&'a Task),
    ListVoices,
    Sample(&'a str),
    Speak(&'a Speech),
}

impl Call<'_> {
    pub fn format(&self) -> Format {
        let voice_note = match self {
            Self::Speak(input) => input.voice_note,
            Self::Get(task) => task.voice_note,
            Self::Generate(_) | Self::ListVoices | Self::Sample(_) => false,
        };
        if voice_note {
            Format::VoiceNote
        } else {
            Format::Mp3
        }
    }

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
            Self::ListVoices => ("sound.list_voices", json!({"source":"voicecaster"})),
            Self::Sample(id) => (
                "sound.get_voice",
                json!({"voice_id":id,"include_preview":true}),
            ),
            Self::Speak(input) => (
                "sound.extend_audio",
                json!({
                    "voice_id":input.voice,
                    "seconds":input.seconds,
                    "caption":{"description":input.style.as_deref().unwrap_or("One person speaks, close and clear.")},
                    "transcript":[{"text":input.text, "throughout":true}]
                }),
            ),
            Self::Get(task) => ("sound.get_audio_result", json!({"task_id":task.task_id})),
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
                "Shorten the input so the escaped request fits in 16 KiB.",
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
                Self::Generate(_) => Error::Lost {
                    command: Generate::NAME,
                    source: Box::new(error),
                },
                Self::Speak(_) => Error::Lost {
                    command: Speak::NAME,
                    source: Box::new(error),
                },
                Self::ListVoices | Self::Sample(_) => error,
                Self::Get(task) => error.collect(self.format().collection(&task.task_id)),
            },
            Error::Input(_)
            | Error::BeforeSend(_)
            | Error::Stdin(_)
            | Error::Login
            | Error::Unavailable
            | Error::RateLimited
            | Error::RetryAfter(_)
            | Error::Quota(_)
            | Error::Forbidden(_)
            | Error::VoicesStatus(_)
            | Error::Refused
            | Error::Rejected { .. }
            | Error::UnknownVoice
            | Error::Lost { .. }
            | Error::Collect { .. }
            | Error::Encode(_)
            | Error::Opus(_)
            | Error::Asset(_)
            | Error::Output(_) => error,
        }
    }
}
