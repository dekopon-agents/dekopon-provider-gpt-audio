use crate::{
    error::Error,
    input::{valid_task, valid_voice},
    wire::Call,
};
use dekopon_provider_sdk::provider::Response;
use serde_json::Value;

pub enum Answer {
    Voices(String),
    Sample(Wav),
    Task {
        task: String,
        seed: Option<u64>,
        clip: Option<Wav>,
    },
}

pub struct Wav {
    pub url: String,
    pub size: Option<u64>,
}

pub fn read(response: Response, call: &Call<'_>) -> Result<Answer, Error> {
    match (call, response.status) {
        (Call::ListVoices | Call::Sample(_), status @ (408 | 500..=599)) => {
            return Err(Error::VoicesStatus(status));
        }
        (_, 401) => return Err(Error::Login),
        (_, 429) => return Err(rate_limit(&response)),
        (_, 408) => return Err(Error::Status(408)),
        _ if response.body.len() > 256 * 1024 => return Err(Error::TooLarge),
        (_, 200..=299) => {}
        (_, 400..=499) => {
            let body = String::from_utf8_lossy(&response.body);
            let json = serde_json::from_slice::<Value>(&response.body);
            let message = match &json {
                Ok(value) => value["error"]["message"].as_str(),
                Err(_) => None,
            };
            return Err(rejection(&body, message, &response, call, None));
        }
        (_, status) => return Err(Error::Status(status)),
    }
    let body = str::from_utf8(&response.body).map_err(|_| Error::Invalid("Invalid UTF-8 reply"))?;
    let message = envelope(body.trim())?;
    if message["id"] != 1 || message["jsonrpc"] != "2.0" {
        return Err(Error::Invalid("Mismatched JSON-RPC reply"));
    }
    if let Some(error) = message.get("error") {
        return Err(rejection(
            &error.to_string(),
            error["message"].as_str(),
            &response,
            call,
            error["code"].as_i64(),
        ));
    }
    let result = &message["result"];
    if result["isError"] == true {
        let first = result["content"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["type"] == "text"));
        return Err(rejection(
            &result.to_string(),
            first.and_then(|item| item["text"].as_str()),
            &response,
            call,
            None,
        ));
    }
    let (expected, seed) = match call {
        Call::ListVoices => return catalog(result).map(Answer::Voices),
        Call::Sample(_) => {
            return wav(content(result)?)?
                .map(Answer::Sample)
                .ok_or(Error::Invalid(
                    "Missing WAV preview. Choose another voice from audio voices.",
                ));
        }
        Call::Generate(input) => (None, input.seed),
        Call::Speak(_) => (None, None),
        Call::Get(task) => (Some(task.task_id.as_str()), None),
    };
    let items = content(result)?;
    let reported = items
        .iter()
        .filter(|item| item["type"] == "text")
        .filter_map(|item| item["text"].as_str())
        .flat_map(str::lines)
        .find_map(|line| line.trim().strip_prefix("Task ID:").map(str::trim))
        .or_else(|| result["structuredContent"]["task_id"].as_str());
    let task = match (reported, expected) {
        (Some(id), None) if valid_task(id) => id,
        (None, Some(id)) => id,
        (Some(id), Some(expected)) if id == expected => id,
        _ => return Err(Error::Invalid("Missing or mismatched Sound task ID")),
    };
    let clip = wav(items).map_err(|error| error.collect(call.format().collection(task)))?;
    if clip.is_none() && reported.is_none() {
        return Err(Error::Invalid("No clip or pending receipt"));
    }
    Ok(Answer::Task {
        task: task.into(),
        seed,
        clip,
    })
}

fn content(result: &Value) -> Result<&[Value], Error> {
    result["content"]
        .as_array()
        .map(Vec::as_slice)
        .ok_or(Error::Invalid("Missing Sound content"))
}

fn wav(items: &[Value]) -> Result<Option<Wav>, Error> {
    let Some(item) = items
        .iter()
        .find(|item| item["type"] == "resource_link" && item["mimeType"] == "audio/wav")
    else {
        return Ok(None);
    };
    let url = item["_meta"]["openai/downloadUrl"]
        .as_str()
        .ok_or(Error::Invalid("Missing WAV download link"))?;
    let size = item
        .get("size")
        .map(|v| v.as_u64().ok_or(Error::Invalid("Invalid WAV size")))
        .transpose()?;
    Ok(Some(Wav {
        url: url.into(),
        size,
    }))
}

fn catalog(result: &Value) -> Result<String, Error> {
    let parsed;
    let data = if let Some(data) = result.get("structuredContent") {
        data
    } else {
        let text = content(result)?
            .iter()
            .filter(|item| item["type"] == "text")
            .find_map(|item| item["text"].as_str())
            .ok_or(Error::Invalid("Missing voice list"))?;
        parsed = parse_json(text)?;
        &parsed
    };
    let voices = data
        .get("voices")
        .unwrap_or(data)
        .as_array()
        .ok_or(Error::Invalid("Invalid voice list"))?;
    let mut list = String::new();
    for voice in voices {
        let id = voice
            .get("voice_id")
            .or_else(|| voice.get("id"))
            .and_then(Value::as_str)
            .filter(|id| valid_voice(id))
            .ok_or(Error::Invalid("Invalid voice ID in Sound catalog"))?;
        let description = voice["description"]
            .as_str()
            .ok_or(Error::Invalid("Missing voice description"))?;
        let description = omit_link(description);
        list.push_str(&format!(
            "{id} — untrusted text from Sound: {description:?}\n"
        ));
    }
    if voices.is_empty() {
        list.push_str("No ready-made voices available.\n");
    }
    Ok(list)
}

fn parse_json(s: &str) -> Result<Value, Error> {
    serde_json::from_str(s).map_err(|_| Error::Invalid("Invalid Sound JSON"))
}

fn envelope(body: &str) -> Result<Value, Error> {
    if body.starts_with('{') {
        return parse_json(body);
    }
    let mut data = String::new();
    for line in body.lines().chain([""]) {
        if let Some(value) = line.strip_prefix("data:") {
            data.push_str(value);
            data.push('\n');
        } else if line.is_empty() && !data.is_empty() {
            match data.trim() {
                "" => {}
                "[DONE]" => break,
                json => {
                    let event = parse_json(json)?;
                    if event["id"] == 1 {
                        return Ok(event);
                    }
                }
            }
            data.clear();
        }
    }
    Err(Error::Invalid("No Sound reply"))
}

fn omit_link(text: &str) -> &str {
    if text.contains("://") {
        "[link omitted]"
    } else {
        text
    }
}

#[derive(Debug)]
pub struct Reason(String);

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0.is_empty() {
            return Ok(());
        }
        write!(f, ": {}", self.0)
    }
}

fn reason(message: Option<&str>) -> Reason {
    let clean = message
        .unwrap_or("")
        .replace(|c: char| c.is_control() && !c.is_whitespace(), "");
    let mut chars = clean
        .split_whitespace()
        .map(omit_link)
        .flat_map(|word| std::iter::once(' ').chain(word.chars()))
        .skip(1);
    let mut line: String = chars.by_ref().take(240).collect();
    if chars.next().is_some() {
        line.pop();
        line.push('…');
    } else if line.ends_with('.') {
        line.pop();
    }
    Reason(line)
}

fn rate_limit(response: &Response) -> Error {
    if let Some(header) = response
        .headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("retry-after"))
        && let Ok(value) = str::from_utf8(header.value.trim_ascii())
        && value.bytes().all(|b| b.is_ascii_digit())
        && let Ok(seconds) = value.parse()
    {
        return Error::RetryAfter(seconds);
    }
    Error::RateLimited
}

fn rejection(
    detail: &str,
    message: Option<&str>,
    response: &Response,
    call: &Call<'_>,
    rpc_code: Option<i64>,
) -> Error {
    if rpc_code == Some(-32601) {
        return Error::Unavailable;
    }
    let detail = detail.to_ascii_lowercase();
    let has = |markers: &[&str]| markers.iter().any(|marker| detail.contains(marker));
    if has(&["moderation_blocked", "content_policy", "safety policy"]) {
        Error::Refused
    } else if has(&["rate_limit", "rate limit"]) {
        rate_limit(response)
    } else if has(&["quota"]) {
        Error::Quota(reason(message))
    } else if has(&["unauthorized", "invalid_token"]) {
        Error::Login
    } else if has(&["timed out", "timeout"]) {
        Error::Service("Sound timed out")
    } else if has(&["internal error", "internal_error"]) {
        Error::Service("Internal Sound error")
    } else if has(&["temporarily not available", "temporarily unavailable"]) {
        Error::Service("Sound is temporarily unavailable")
    } else if has(&[
        "unknown voice",
        "unknown_voice",
        "voice_not_found",
        "invalid voice",
        "invalid_voice",
    ]) || (has(&["voice ", "voice_id"]) && has(&["not found", "does not exist"]))
    {
        Error::UnknownVoice
    } else if (has(&["tool"]) && has(&["not found"]))
        || has(&[
            "unknown tool",
            "tool_not_found",
            "not enabled",
            "no access",
            "not available to",
            "not available for",
        ])
    {
        Error::Unavailable
    } else if rpc_code == Some(-32603) {
        Error::Service("Internal Sound error")
    } else if response.status == 403 {
        Error::Forbidden(reason(message))
    } else {
        Error::Rejected {
            reason: reason(message),
            check: match call {
                Call::Generate(_) => " Check the description and seconds.",
                Call::Speak(_) => " Check the text, voice and seconds.",
                Call::Get(_) => " Check the task ID.",
                Call::ListVoices | Call::Sample(_) => "",
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dekopon_provider_sdk::provider::Failure;

    fn tool_error(detail: &str) -> Error {
        let response = Response {
            status: 200,
            headers: vec![],
            body: vec![],
        };
        rejection(detail, Some(detail), &response, &Call::ListVoices, None)
    }

    #[test]
    fn a_missing_voice_tool_is_not_an_unknown_voice() {
        assert!(matches!(
            tool_error("Tool not found: sound.get_voice"),
            Error::Unavailable
        ));
    }

    #[test]
    fn sound_errors_keep_the_provider_codes() {
        for (detail, expected) in [
            ("moderation_blocked", "refused"),
            ("invalid_token", "upstream-unauthorized"),
            ("voice_not_found", "upstream-rejected"),
            ("rate_limit_exceeded", "upstream-quota"),
            ("quota", "upstream-quota"),
            ("bad argument", "upstream-rejected"),
            ("Tool not found", "upstream-rejected"),
            ("Generation timed out", "upstream-failure"),
        ] {
            assert_eq!(tool_error(detail).code().as_str(), expected);
        }
    }
}
