use crate::error::Error;
use dekopon_provider_sdk::provider;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::io::Read;

pub const MAX_SECONDS: u32 = 180;
const CHARACTERS: usize = 4000;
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
        if !(0.1..=f64::from(MAX_SECONDS)).contains(&self.seconds)
            || (self.seconds * 10.0).fract() != 0.0
        {
            return Err(Error::Input(
                "Use --seconds from 0.1 to 180 in tenths of a second.",
            ));
        }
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
        if self.prompt == "-" {
            self.prompt.clear();
            provider::stdin()
                .ok_or(Error::Input(
                    "Pipe a description into audio generate --prompt -.",
                ))?
                .take((4 * CHARACTERS + 1) as u64)
                .read_to_string(&mut self.prompt)
                .map_err(|e| Error::Stdin(e.kind()))?;
        }
        self.validate()
    }
}

#[derive(clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Task {
    /// Task ID printed by audio generate
    #[arg(value_name = "TASK")]
    #[schemars(regex(pattern = "^(?:ag|audiogen)_[a-f0-9]{32}$"))]
    pub task_id: String,
}

impl Task {
    pub fn validate(&self) -> Result<(), Error> {
        if valid_task(&self.task_id) {
            Ok(())
        } else {
            Err(Error::Input("Use the task ID printed by audio generate."))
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
