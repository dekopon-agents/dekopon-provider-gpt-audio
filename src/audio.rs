use crate::{error::Error, input::MAX_SECONDS, response::Wav};
use dekopon_provider_sdk::{
    asset::Encoding,
    provider::{Assets, Http, Request, method},
};
use opus_pure::{Application, MAX_PACKET_BYTES, OggOpusWriter, OpusEncoder, OpusHead, RateControl};
use rusty_mp3::{Mp3Encoder, Mp3EncoderConfig};
use url::Url;

const RATE: u32 = 48_000;
const BYTES_PER_SECOND: u32 = RATE * 4;
const MAX_PCM: u32 = BYTES_PER_SECOND * MAX_SECONDS;

#[derive(Clone, Copy)]
pub enum Format {
    Mp3,
    VoiceNote,
}

impl Format {
    pub fn collection(self, task: &str) -> String {
        match self {
            Self::Mp3 => format!("audio get {task}"),
            Self::VoiceNote => format!("audio get {task} --voice-note"),
        }
    }

    pub fn attach(self, http: &Http, assets: Assets, clip: &Wav) -> Result<&'static str, Error> {
        let wav = download(http, &clip.url, clip.size)?;
        let samples = pcm(&wav)?;
        match self {
            Self::Mp3 => {
                mp3(assets, samples)?;
                Ok("MP3")
            }
            Self::VoiceNote => {
                voice_note(assets, samples)?;
                Ok("Voice note")
            }
        }
    }
}

fn download(http: &Http, address: &str, size: Option<u64>) -> Result<Vec<u8>, Error> {
    let url = Url::parse(address).map_err(|_| Error::Invalid("Malformed WAV link"))?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !url
            .domain()
            .and_then(|d| d.strip_suffix(".oaiusercontent.com"))
            .is_some_and(|prefix| prefix.split('.').all(|label| !label.is_empty()))
    {
        return Err(Error::Invalid("Untrusted WAV destination"));
    }
    if size.is_some_and(|n| n > u64::from(MAX_PCM + 44)) {
        return Err(Error::TooLarge);
    }
    let response = http.send(Request {
        method: method::GET.into(),
        uri: url.into(),
        headers: vec![],
        body: vec![],
    })?;
    if response.status != 200 {
        return Err(Error::Status(response.status));
    }
    let wav = response.body;
    if size.is_some_and(|n| n != wav.len() as u64) {
        return Err(Error::Invalid("WAV length differs from the reported size"));
    }
    Ok(wav)
}

fn pcm(wav: &[u8]) -> Result<&[u8], Error> {
    let (header, samples) = wav
        .split_first_chunk::<44>()
        .ok_or(Error::Invalid("Truncated WAV header"))?;
    if samples.len() > MAX_PCM as usize {
        return Err(Error::TooLarge);
    }
    let pcm = samples.len() as u32;
    if pcm == 0
        || !pcm.is_multiple_of(4)
        || header[40..] != pcm.to_le_bytes()
        || &header[..4] != b"RIFF"
        || header[4..8] != (pcm + 36).to_le_bytes()
        || &header[8..24] != b"WAVEfmt \x10\0\0\0\x01\0\x02\0"
        || header[24..28] != RATE.to_le_bytes()
        || header[28..32] != BYTES_PER_SECOND.to_le_bytes()
        || &header[32..40] != b"\x04\0\x10\0data"
    {
        return Err(Error::Invalid(
            "Expected a complete 48 kHz stereo 16-bit PCM WAV",
        ));
    }

    Ok(samples)
}

fn voice_note(assets: Assets, samples: &[u8]) -> Result<(), Error> {
    const FRAME: usize = RATE as usize / 50;
    let mut mono =
        samples.as_chunks::<4>().0.iter().map(|&[a, b, c, d]| {
            i16::midpoint(i16::from_le_bytes([a, b]), i16::from_le_bytes([c, d]))
        });
    let mut encoder = OpusEncoder::new(RATE as i32, 1, Application::Voip)?;
    encoder.bitrate_bps = 32_000;
    encoder.rate_control = RateControl::Cbr;
    encoder.complexity = 5;
    let writer = assets.allocate("audio/ogg", Encoding::Identity)?;
    let mut ogg = OggOpusWriter::new(Vec::new(), OpusHead::for_encoder(&encoder, RATE))?;
    let mut packet = [0; MAX_PACKET_BYTES];
    // Flush the encoder delay with silence, counting only real samples and the pre-skip.
    let mut remaining = mono.len() + encoder.lookahead();
    while remaining > 0 {
        let frame: [i16; FRAME] = std::array::from_fn(|_| mono.next().unwrap_or(0));
        let n = encoder.encode_s16(&frame, FRAME, &mut packet)?;
        let duration = remaining.min(FRAME);
        ogg.write_packet_with_duration(&packet[..n], duration as u32)?;
        remaining -= duration;
        if let Some(page) = ogg.get_mut()
            && !page.is_empty()
        {
            writer.write_all(page)?;
            page.clear();
        }
    }
    writer.write_all(&ogg.finish()?)?;
    assets.attach(writer)?;
    Ok(())
}

fn mp3(assets: Assets, samples: &[u8]) -> Result<(), Error> {
    let mut encoder = Mp3Encoder::new(Mp3EncoderConfig {
        bitrate_kbps: 192,
        vbr_quality: None,
    });
    encoder.push_pcm_s16le(samples, 2, RATE)?;
    encoder.finish();
    let writer = assets.allocate("audio/mpeg", Encoding::Identity)?;
    let mut buffer = Vec::with_capacity(64 * 1024);
    loop {
        match encoder.next_packet() {
            Ok(packet) => {
                if buffer.len() + packet.len() > buffer.capacity() {
                    writer.write_all(&buffer)?;
                    buffer.clear();
                }
                buffer.extend_from_slice(&packet);
            }
            Err(rusty_mp3::Error::Eof) => break,
            Err(error) => return Err(error.into()),
        }
    }
    writer.write_all(&buffer)?;
    assets.attach(writer)?;
    Ok(())
}
