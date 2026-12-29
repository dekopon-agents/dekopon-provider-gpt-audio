use crate::response::Reason;
use dekopon_provider_sdk::{
    asset,
    provider::{Code, Failure, HttpErrorCode},
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Input(&'static str),
    #[error("Could not read the piped text ({0}). Pipe UTF-8 text.")]
    Stdin(std::io::ErrorKind),
    #[error("ChatGPT rejected the login. Ask the maintainer to sign in again.")]
    Login,
    #[error("This login lacks Sound access. Ask the maintainer for a subscription with Sound.")]
    Unavailable,
    #[error("Sound is rate limited. Wait before trying again.")]
    RateLimited,
    #[error("Sound is rate limited. Try again after {0} seconds.")]
    RetryAfter(u64),
    #[error(
        "The ChatGPT subscription's Sound allowance looks used up{0}. A short wait won't help."
    )]
    Quota(Reason),
    #[error(
        "Sound blocked this clip. The decision is final. Do not retry or rephrase the request."
    )]
    Refused,
    #[error("Sound rejected the request{reason}.{check}")]
    Rejected { reason: Reason, check: &'static str },
    #[error("Sound refused access (HTTP 403){0}. Ask the maintainer.")]
    Forbidden(Reason),
    #[error("Sound answered HTTP {0}. No clip was asked for, so trying again costs nothing.")]
    VoicesStatus(u16),
    #[error("Unknown voice. Choose a voice ID from audio voices.")]
    UnknownVoice,
    #[error("HTTP {0}")]
    Status(u16),
    #[error("{0}")]
    Service(&'static str),
    #[error("Request could not be sent ({0}). Ask the maintainer to check the broker and network")]
    BeforeSend(HttpErrorCode),
    #[error("HTTP request failed ({0})")]
    Transport(HttpErrorCode),
    #[error("The response exceeded the size limit")]
    TooLarge,
    #[error("{0}")]
    Invalid(&'static str),
    #[error(
        "Sound did not return a usable answer ({source}). A clip may have been made. Do not run audio {command} again blindly."
    )]
    Lost {
        command: &'static str,
        source: Box<Error>,
    },
    #[error("{source}. To collect the clip, try {command}.")]
    Collect { command: String, source: Box<Error> },
    #[error("MP3 encoding failed ({0})")]
    Encode(#[from] rusty_mp3::Error),
    #[error("Opus encoding failed ({0})")]
    Opus(#[from] opus_pure::Error),
    #[error("Asset operation failed ({0})")]
    Asset(asset::AssetErrorCode),
    #[error("Could not write the result ({0})")]
    Output(std::io::ErrorKind),
}

impl Error {
    pub fn collect(self, command: String) -> Self {
        Self::Collect {
            command,
            source: Box::new(self),
        }
    }
}

impl From<asset::AssetError> for Error {
    fn from(error: asset::AssetError) -> Self {
        Self::Asset(error.code)
    }
}

impl From<dekopon_provider_sdk::provider::HttpError> for Error {
    fn from(error: dekopon_provider_sdk::provider::HttpError) -> Self {
        match error.code {
            HttpErrorCode::ResponseTooLarge => Self::TooLarge,
            HttpErrorCode::RequestTooLarge => {
                Self::Input("Request exceeds the broker limit. Shorten the input.")
            }
            // The broker can also deny a response after the POST has reached Sound.
            HttpErrorCode::Denied
            | HttpErrorCode::Timeout
            | HttpErrorCode::Protocol
            | HttpErrorCode::Internal => Self::Transport(error.code),
            HttpErrorCode::HostCallLimit
            | HttpErrorCode::Dns
            | HttpErrorCode::Connect
            | HttpErrorCode::Tls
            | HttpErrorCode::InvalidMethod
            | HttpErrorCode::InvalidUri
            | HttpErrorCode::InvalidHeader => Self::BeforeSend(error.code),
        }
    }
}

impl Failure for Error {
    fn code(&self) -> Code {
        match self {
            Self::Input(_) | Self::Stdin(_) => Code::INVALID_INPUT,
            Self::Login | Self::Forbidden(_) => Code::new("upstream-unauthorized"),
            Self::Unavailable | Self::Rejected { .. } | Self::UnknownVoice => {
                Code::new("upstream-rejected")
            }
            Self::RateLimited | Self::RetryAfter(_) => Code::new("upstream-quota").exiting(75),
            Self::Quota(_) => Code::new("upstream-quota"),
            Self::Refused => Code::new("refused"),
            Self::VoicesStatus(_)
            | Self::Status(_)
            | Self::Service(_)
            | Self::BeforeSend(_)
            | Self::Transport(_)
            | Self::Output(_) => Code::new("upstream-failure"),
            Self::TooLarge => Code::new("response-too-large"),
            Self::Invalid(_) | Self::Encode(_) | Self::Opus(_) => Code::new("response-invalid"),
            Self::Asset(_) => Code::new("asset-failure"),
            Self::Lost { source, .. } => source.code().exiting(5),
            Self::Collect { source, .. } => source.code(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{input::Description, wire::Call};
    use dekopon_provider_sdk::provider::HttpError;

    #[test]
    fn generation_warns_when_dispatch_cannot_be_ruled_out() {
        let input = Description {
            prompt: "water".into(),
            seconds: 1.0,
            seed: None,
        };
        for (code, expected, uncertain) in [
            (HttpErrorCode::Denied, "upstream-failure", true),
            (HttpErrorCode::Connect, "upstream-failure", false),
            (HttpErrorCode::RequestTooLarge, "invalid-input", false),
            (HttpErrorCode::Timeout, "upstream-failure", true),
            (HttpErrorCode::ResponseTooLarge, "response-too-large", true),
        ] {
            let error = Call::Generate(&input).failure(
                HttpError {
                    code,
                    message: "private".into(),
                }
                .into(),
            );
            assert_eq!(error.code().as_str(), expected);
            assert_eq!(error.to_string().contains("may have been made"), uncertain);
            assert!(!error.to_string().contains("private"));
        }
    }
}
