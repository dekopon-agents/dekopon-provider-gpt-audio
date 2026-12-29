use dekopon_provider_sdk::{
    EffectKind, RiskLevel,
    provider::{Assets, Capability, Http, Proposal, Provider, Stdout, Usage},
};
use error::Error;
use std::io::Write;

mod audio;
mod commands;
mod error;
mod input;
mod response;
mod wire;

pub struct GptAudio;
pub struct Generate;
pub struct Get;
pub struct Voices;
pub struct Speak;

impl Provider for GptAudio {
    const ID: &'static str = "gpt-audio";
    const COMMAND_WORDS: &'static [&'static str] = &["audio"];
    const DESCRIPTION: &'static str = "Make and attach audio clips with a ChatGPT subscription";
    type Args = commands::Audio;
    type Capabilities = (Generate, Get, Voices, Speak);

    fn propose(args: Self::Args, stdin_piped: bool) -> Result<Proposal<Self>, Usage> {
        commands::propose(args, stdin_piped)
    }
}

impl Capability for Generate {
    type Provider = GptAudio;
    const NAME: &'static str = "generate";
    const DESCRIPTION: &'static str =
        "Generate one sound using the subscription and attach it if ready";
    const EFFECT: EffectKind = EffectKind::ExternalWrite;
    const RISK: RiskLevel = RiskLevel::Medium;
    type Input = input::Description;
    type Needs = (Http, Assets);
    type Error = Error;

    fn run(mut input: Self::Input, needs: Self::Needs, out: &mut Stdout) -> Result<(), Error> {
        input.resolve()?;
        run(wire::Call::Generate(&input), needs, out)
    }
}

impl Capability for Get {
    type Provider = GptAudio;
    const NAME: &'static str = "get";
    const DESCRIPTION: &'static str = "Check an existing task once and attach the finished clip";
    const EFFECT: EffectKind = EffectKind::LocalWrite;
    const RISK: RiskLevel = RiskLevel::Low;
    type Input = input::Task;
    type Needs = (Http, Assets);
    type Error = Error;

    fn run(input: Self::Input, needs: Self::Needs, out: &mut Stdout) -> Result<(), Error> {
        input.validate()?;
        run(wire::Call::Get(&input), needs, out)
    }
}

impl Capability for Voices {
    type Provider = GptAudio;
    const NAME: &'static str = "voices";
    const DESCRIPTION: &'static str = "List ready-made voices or attach a sample MP3";
    const EFFECT: EffectKind = EffectKind::ReadOnly;
    const RISK: RiskLevel = RiskLevel::Low;
    type Input = input::Voices;
    type Needs = (Http, Assets);
    type Error = Error;

    fn run(input: Self::Input, needs: Self::Needs, out: &mut Stdout) -> Result<(), Error> {
        input.validate()?;
        let call = match &input.voice {
            Some(id) => wire::Call::Sample(id),
            None => wire::Call::ListVoices,
        };
        run(call, needs, out)
    }
}

impl Capability for Speak {
    type Provider = GptAudio;
    const NAME: &'static str = "speak";
    const DESCRIPTION: &'static str =
        "Use the subscription to speak in a chosen voice and attach an MP3 or voice note";
    const EFFECT: EffectKind = EffectKind::ExternalWrite;
    const RISK: RiskLevel = RiskLevel::Medium;
    type Input = input::Speech;
    type Needs = (Http, Assets);
    type Error = Error;

    fn run(mut input: Self::Input, needs: Self::Needs, out: &mut Stdout) -> Result<(), Error> {
        input.resolve()?;
        run(wire::Call::Speak(&input), needs, out)
    }
}

fn run(
    call: wire::Call<'_>,
    (http, assets): (Http, Assets),
    out: &mut Stdout,
) -> Result<(), Error> {
    let request = call.request()?;
    let answer = http
        .send(request)
        .map_err(Error::from)
        .and_then(|response| response::read(response, &call))
        .map_err(|error| call.failure(error))?;
    let format = call.format();
    let (task, seed, clip) = match answer {
        response::Answer::Voices(list) => {
            return out
                .write_all(list.as_bytes())
                .map_err(|e| Error::Output(e.kind()));
        }
        response::Answer::Sample(wav) => {
            let label = format.attach(&http, assets, &wav)?;
            return writeln!(out, "Sample {label} attached.").map_err(|e| Error::Output(e.kind()));
        }
        response::Answer::Task { task, seed, clip } => (task, seed, clip),
    };
    let mut receipt = format!("Task ID: {task}\n");
    if let Some(seed) = seed {
        receipt.push_str(&format!("Seed: {seed}\n"));
    }
    let collect = |error: Error| error.collect(format.collection(&task));
    let output_error = |e: std::io::Error| collect(Error::Output(e.kind()));
    // A timeout or exhausted asset budget can replace the guest's error and discard stderr.
    out.write_all(receipt.as_bytes()).map_err(output_error)?;
    match clip {
        Some(wav) => {
            let label = format.attach(&http, assets, &wav).map_err(collect)?;
            writeln!(out, "{label} attached.")
        }
        None => writeln!(out, "Wait, then run\n{}", format.collection(&task)),
    }
    .map_err(output_error)
}

mod export {
    dekopon_provider_sdk::export!(super::GptAudio);
}
