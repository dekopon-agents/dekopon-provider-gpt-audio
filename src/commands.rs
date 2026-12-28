use crate::{Generate, Get, GptAudio, input};
use clap::{Parser, Subcommand};
use dekopon_provider_sdk::provider::{Proposal, Usage};

#[derive(Parser)]
#[command(
    name = "audio",
    about = "Make an MP3 with ChatGPT Sound. Each clip uses the subscription.",
    after_help = "Describe 0.1 to 180 seconds of sound in tenths of a second. Sound cannot sing, clone a voice, or edit a file.
If the clip is pending, wait and run the printed audio get command.
To share the attachment, use its actual chat-asset number.

  audio generate --prompt \"water tinkling into a glass\" --seconds 8
  asset send chat-asset:1"
)]
pub struct Audio {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Make one clip using the subscription
    Generate(input::Description),
    /// Check once and attach the MP3 if ready
    Get(input::Task),
}

pub fn propose(args: Audio, stdin_piped: bool) -> Result<Proposal<GptAudio>, Usage> {
    match args.action {
        Action::Generate(input) => {
            if input.prompt == "-" && !stdin_piped {
                return Err(Usage::new(
                    "Pipe a description into audio generate --prompt -.",
                ));
            }
            input.validate().map_err(|e| Usage::new(e.to_string()))?;
            Ok(Proposal::to::<Generate>(input))
        }
        Action::Get(task) => {
            task.validate().map_err(|e| Usage::new(e.to_string()))?;
            Ok(Proposal::to::<Get>(task))
        }
    }
}
