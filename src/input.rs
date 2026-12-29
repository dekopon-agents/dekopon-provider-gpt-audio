use crate::error::Error;
use dekopon_provider_sdk::provider;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::io::Read;

pub const MAX_SECONDS: u32 = 180;
const CHARACTERS: usize = 4000;
const SPEECH_CHARACTERS: usize = 8000;
const VOICE_PATTERN: &str = "^voice_[A-Za-z0-9_-]+$";
const MAX_SEED: u64 = 9_007_199_254_740_991;

#[derive(clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Description {
    /// Describe the sound in 1 to 4,000 characters, or use - for piped text
    #[arg(long)]
    #[schemars(length(min = 1, max = CHARACTERS))]
    pub prompt: String,
    /// Duration from 0.1 to 180 in tenths of a second
    #[arg(long)]
    #[schemars(range(min = 0.1, max = MAX_SECONDS))]
    pub seconds: f64,
    /// Optional seed from 0 to 9007199254740991
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = MAX_SEED))]
    pub seed: Option<u64>,
}

impl Description {
    pub fn validate(&self) -> Result<(), Error> {
        duration(self.seconds)?;
        if self.seed.is_some_and(|s| s > MAX_SEED) {
            return Err(Error::Input("Use a seed from 0 to 9007199254740991."));
        }
        if self.prompt.trim().is_empty() || self.prompt.chars().count() > CHARACTERS {
            return Err(Error::Input(
                "Describe the sound in 1 to 4,000 nonblank characters.",
            ));
        }
        Ok(())
    }

    pub fn resolve(&mut self) -> Result<(), Error> {
        read_text(&mut self.prompt, CHARACTERS, PROMPT_PIPE)?;
        self.validate()
    }
}

pub const PROMPT_PIPE: &str = "Pipe a description into audio generate --prompt -.";
pub const SPEECH_PIPE: &str = "Pipe text into audio speak --voice VOICE --seconds SECONDS -.";

fn read_text(text: &mut String, limit: usize, hint: &'static str) -> Result<(), Error> {
    if text == "-" {
        text.clear();
        provider::stdin()
            .ok_or(Error::Input(hint))?
            .take((4 * limit + 1) as u64)
            .read_to_string(text)
            .map_err(|e| Error::Stdin(e.kind()))?;
    }
    Ok(())
}

fn duration(seconds: f64) -> Result<(), Error> {
    if !(0.1..=f64::from(MAX_SECONDS)).contains(&seconds) || (seconds * 10.0).fract() != 0.0 {
        return Err(Error::Input(
            "Use --seconds from 0.1 to 180 in tenths of a second.",
        ));
    }
    Ok(())
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Voices {
    /// Ready-made voice ID from audio voices
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = VOICE_PATTERN))]
    pub voice: Option<String>,
    /// Attach an MP3 preview of this voice
    #[arg(long)]
    #[serde(default)]
    pub sample: bool,
}

impl Voices {
    pub fn validate(&self) -> Result<(), Error> {
        match (&self.voice, self.sample) {
            (None, false) => Ok(()),
            (Some(id), true) => validate_voice(id),
            _ => Err(Error::Input(
                "Use audio voices to list voices or audio voices VOICE --sample to hear one.",
            )),
        }
    }
}

pub fn valid_voice(id: &str) -> bool {
    id.strip_prefix("voice_").is_some_and(|suffix| {
        !suffix.is_empty()
            && suffix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    })
}

fn validate_voice(id: &str) -> Result<(), Error> {
    if valid_voice(id) {
        Ok(())
    } else {
        Err(Error::Input(
            "Use a voice ID from audio voices, such as voice_abc.",
        ))
    }
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Speech {
    /// Voice ID from audio voices
    #[arg(long)]
    #[schemars(regex(pattern = VOICE_PATTERN))]
    pub voice: String,
    /// Duration from 0.1 to 180 in tenths of a second
    #[arg(long)]
    #[schemars(range(min = 0.1, max = MAX_SECONDS))]
    pub seconds: f64,
    /// Describe the delivery and setting
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// Attach a voice note for a phone chat instead of an MP3
    #[arg(long)]
    #[serde(
        default,
        rename = "voiceNote",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub voice_note: bool,
    /// Speak 1 to 8,000 characters, or use - for piped text
    #[schemars(length(min = 1, max = SPEECH_CHARACTERS))]
    pub text: String,
}

impl Speech {
    pub fn validate(&self) -> Result<(), Error> {
        validate_voice(&self.voice)?;
        duration(self.seconds)?;
        if self.text.trim().is_empty() || self.text.chars().count() > SPEECH_CHARACTERS {
            return Err(Error::Input(
                "Provide 1 to 8,000 characters of nonblank speech text.",
            ));
        }
        Ok(())
    }

    pub fn resolve(&mut self) -> Result<(), Error> {
        read_text(&mut self.text, SPEECH_CHARACTERS, SPEECH_PIPE)?;
        self.validate()
    }
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Task {
    /// Task ID printed by audio generate or audio speak
    #[arg(value_name = "TASK")]
    #[schemars(regex(pattern = "^(?:ag|audiogen)_[a-f0-9]{32}$"))]
    pub task_id: String,
    /// Collect pending speech as a voice note instead of an MP3
    #[arg(long)]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub voice_note: bool,
}

impl Task {
    pub fn validate(&self) -> Result<(), Error> {
        if valid_task(&self.task_id) {
            Ok(())
        } else {
            Err(Error::Input(
                "Use the task ID printed by audio generate or audio speak.",
            ))
        }
    }
}

pub fn valid_task(id: &str) -> bool {
    id.split_once('_').is_some_and(|(prefix, suffix)| {
        matches!(prefix, "ag" | "audiogen")
            && suffix.len() == 32
            && suffix
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}
