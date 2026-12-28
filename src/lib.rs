use dekopon_provider_sdk::{
    EffectKind, RiskLevel,
    provider::{Assets, Capability, Http, Proposal, Provider, Stdout, Usage},
};
use error::Error;
use std::io::Write;

mod commands;
mod error;
mod input;
mod mp3;
mod response;
mod wire;

pub struct GptAudio;
pub struct Generate;
pub struct Get;

impl Provider for GptAudio {
    const ID: &'static str = "gpt-audio";
    const COMMAND_WORDS: &'static [&'static str] = &["audio"];
    const DESCRIPTION: &'static str = "Make and attach MP3 clips with a ChatGPT subscription";
    type Args = commands::Audio;
    type Capabilities = (Generate, Get);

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
    const DESCRIPTION: &'static str = "Check an existing task once and attach the finished MP3";
    const EFFECT: EffectKind = EffectKind::ReadOnly;
    const RISK: RiskLevel = RiskLevel::Low;
    type Input = input::Task;
    type Needs = (Http, Assets);
    type Error = Error;

    fn run(input: Self::Input, needs: Self::Needs, out: &mut Stdout) -> Result<(), Error> {
        input.validate()?;
        run(wire::Call::Get(&input.task_id), needs, out)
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
    let task = answer.task;
    let seed = match call {
        wire::Call::Generate(input) => input.seed,
        wire::Call::Get(_) => None,
    };
    let mut receipt = format!("Task ID: {task}\n");
    if let Some(seed) = seed {
        receipt.push_str(&format!("Seed: {seed}\n"));
    }
    let output_error = |e: std::io::Error| Error::Output(e.kind()).collect(&task);
    // A timeout or exhausted asset budget can replace the guest's error and discard stderr.
    out.write_all(receipt.as_bytes()).map_err(output_error)?;
    match answer.clip {
        response::Clip::Ready { url, size } => {
            mp3::attach(&http, assets, &url, size).map_err(|error| error.collect(&task))?;
            out.write_all(b"MP3 attached.\n")
        }
        response::Clip::Pending => writeln!(out, "Wait, then run\naudio get {task}"),
    }
    .map_err(output_error)
}

mod export {
    dekopon_provider_sdk::export!(super::GptAudio);
}
