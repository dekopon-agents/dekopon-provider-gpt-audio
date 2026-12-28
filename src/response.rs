use crate::{error::Error, input::valid_task, wire::Call};
use dekopon_provider_sdk::provider::Response;
use serde_json::Value;

pub struct Answer {
    pub task: String,
    pub clip: Clip,
}

pub enum Clip {
    Pending,
    Ready { url: String, size: Option<u64> },
}

pub fn read(response: Response, call: &Call<'_>) -> Result<Answer, Error> {
    match response.status {
        401 => return Err(Error::Login),
        429 => return Err(Error::Quota),
        408 => return Err(Error::Status(408)),
        _ if response.body.len() > 256 * 1024 => return Err(Error::TooLarge),
        200..=299 => {}
        400..=499 => {
            return Err(rejection(
                response.status,
                &String::from_utf8_lossy(&response.body),
            ));
        }
        status => return Err(Error::Status(status)),
    }
    let body = str::from_utf8(&response.body).map_err(|_| Error::Invalid("Invalid UTF-8 reply"))?;
    let message = envelope(body.trim())?;
    if message["id"] != 1 || message["jsonrpc"] != "2.0" {
        return Err(Error::Invalid("Mismatched JSON-RPC reply"));
    }
    if let Some(error) = message.get("error") {
        if error["code"] == -32601 {
            return Err(Error::Unavailable);
        }
        let failure = rejection(200, &error.to_string());
        if matches!(failure, Error::Rejected) && error["code"] == -32603 {
            return Err(Error::Invalid("Internal Sound error"));
        }
        return Err(failure);
    }
    let result = &message["result"];
    if result["isError"] == true {
        return Err(rejection(200, &result.to_string()));
    }
    let items = result["content"]
        .as_array()
        .ok_or(Error::Invalid("Missing Sound content"))?;
    let reported = items
        .iter()
        .filter(|item| item["type"] == "text")
        .filter_map(|item| item["text"].as_str())
        .flat_map(str::lines)
        .find_map(|line| line.trim().strip_prefix("Task ID:").map(str::trim))
        .or_else(|| result["structuredContent"]["task_id"].as_str());
    let task = match (reported, call) {
        (Some(id), Call::Generate(_)) if valid_task(id) => id,
        (None, Call::Get(id)) => id,
        (Some(id), Call::Get(expected)) if id == *expected => id,
        _ => return Err(Error::Invalid("Missing or mismatched Sound task ID")),
    };
    let clip = match items
        .iter()
        .find(|item| item["type"] == "resource_link" && item["mimeType"] == "audio/wav")
    {
        Some(item) => {
            let invalid = |reason| Error::Invalid(reason).collect(task);
            let url = item["_meta"]["openai/downloadUrl"]
                .as_str()
                .ok_or_else(|| invalid("Missing WAV download link"))?;
            let size = item
                .get("size")
                .map(|v| v.as_u64().ok_or_else(|| invalid("Invalid WAV size")))
                .transpose()?;
            Clip::Ready {
                url: url.into(),
                size,
            }
        }
        None if reported.is_some() => Clip::Pending,
        None => return Err(Error::Invalid("No clip or pending receipt")),
    };
    Ok(Answer {
        task: task.into(),
        clip,
    })
}

fn envelope(body: &str) -> Result<Value, Error> {
    let parse = |s: &str| {
        serde_json::from_str::<Value>(s).map_err(|_| Error::Invalid("Invalid Sound JSON"))
    };
    if body.starts_with('{') {
        return parse(body);
    }
    let mut data = String::new();
    for line in body.lines().chain([""]) {
        if let Some(value) = line.strip_prefix("data:") {
            data.push_str(value);
            data.push('\n');
        } else if line.is_empty() && !data.is_empty() {
            if data.trim() == "[DONE]" {
                break;
            }
            let event = parse(&data)?;
            if event["id"] == 1 {
                return Ok(event);
            }
            data.clear();
        }
    }
    Err(Error::Invalid("No Sound reply"))
}

fn rejection(status: u16, detail: &str) -> Error {
    let detail = detail.to_ascii_lowercase();
    let has = |markers: &[&str]| markers.iter().any(|marker| detail.contains(marker));
    if has(&[
        "moderation_blocked",
        "content_policy",
        "safety",
        "blocked",
        "refused",
    ]) {
        Error::Refused
    } else if has(&["rate_limit", "rate limit", "quota"]) {
        Error::Quota
    } else if has(&["unauthorized", "invalid_token"]) {
        Error::Login
    } else if (has(&["tool"]) && has(&["not found"]))
        || has(&[
            "unknown tool",
            "tool_not_found",
            "not available",
            "not enabled",
            "no access",
        ])
    {
        Error::Unavailable
    } else if status == 403 {
        Error::Login
    } else {
        Error::Rejected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dekopon_provider_sdk::provider::Failure;

    #[test]
    fn sound_errors_keep_the_provider_codes() {
        for (status, detail, expected) in [
            (400, "moderation_blocked", "refused"),
            (403, "invalid_token", "upstream-unauthorized"),
            (200, "rate_limit_exceeded", "upstream-quota"),
            (200, "Tool not found", "upstream-rejected"),
        ] {
            assert_eq!(rejection(status, detail).code().as_str(), expected);
        }
    }
}
