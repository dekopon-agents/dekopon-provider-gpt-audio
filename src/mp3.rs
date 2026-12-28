use crate::{error::Error, input::MAX_SECONDS};
use dekopon_provider_sdk::{
    asset::Encoding,
    provider::{Assets, Http, Request, method},
};
use rusty_mp3::{Mp3Encoder, Mp3EncoderConfig};
use url::Url;

const RATE: u32 = 48_000;
const BYTES_PER_SECOND: u32 = RATE * 4;
const MAX_PCM: u32 = BYTES_PER_SECOND * MAX_SECONDS;

pub fn attach(http: &Http, assets: Assets, address: &str, size: Option<u64>) -> Result<(), Error> {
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
