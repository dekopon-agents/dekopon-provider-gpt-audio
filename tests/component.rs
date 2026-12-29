use dekopon_gpt_audio_provider::GptAudio;
use dekopon_provider_sdk::{CommandRunOutcome, EffectKind, RiskLevel, provider};
use dekopon_provider_sdk_testkit::Harness;
use serde_json::json;
use std::path::PathBuf;

fn component() -> PathBuf {
    std::env::var_os("DEKOPON_PROVIDER_COMPONENT")
        .expect("build the component first")
        .into()
}

#[test]
fn real_component_conforms_and_describes_cost_limits_and_delivery() {
    dekopon_provider_sdk_testkit::conformance::<GptAudio>(&component()).unwrap();
    let manifest = provider::manifest::<GptAudio>().unwrap();
    assert_eq!(manifest.command_words, ["audio"]);
    assert_eq!(manifest.capabilities.len(), 4);
    for (cap, name, effect, risk) in [
        (
            &manifest.capabilities[0],
            "gpt-audio.generate",
            EffectKind::ExternalWrite,
            RiskLevel::Medium,
        ),
        (
            &manifest.capabilities[1],
            "gpt-audio.get",
            EffectKind::LocalWrite,
            RiskLevel::Low,
        ),
        (
            &manifest.capabilities[2],
            "gpt-audio.voices",
            EffectKind::ReadOnly,
            RiskLevel::Low,
        ),
        (
            &manifest.capabilities[3],
            "gpt-audio.speak",
            EffectKind::ExternalWrite,
            RiskLevel::Medium,
        ),
    ] {
        assert_eq!(cap.id.as_str(), name);
        assert_eq!(cap.effect, effect);
        assert_eq!(cap.risk, risk);
    }
    for args in [
        vec!["--help"],
        vec!["generate", "--help"],
        vec!["get", "--help"],
        vec!["voices", "--help"],
        vec!["speak", "--help"],
    ] {
        let words = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let CommandRunOutcome::Rendered {
            stdout,
            stderr,
            status: 0,
        } = provider::command::<GptAudio>(&words, false)
        else {
            panic!("expected help")
        };
        assert!(stderr.is_empty());
        println!("{stdout}");
        if args.len() == 1 || args[0] == "speak" {
            for text in [
                "150 words a minute",
                "15 words in 6 seconds",
                "audio speak --voice voice_abc --seconds 6 --voice-note",
                "Use --voice-note for a phone chat. Otherwise speech attaches as MP3.",
                "subscription",
            ] {
                assert!(stdout.contains(text));
            }
        }
        assert_eq!(
            stdout.contains("--voice-note"),
            matches!(args[0], "--help" | "speak" | "get")
        );
        if args[0] == "voices" {
            assert!(stdout.contains("audio voices voice_abc --sample"));
        }
        if args.len() == 1 {
            for text in [
                "180 seconds",
                "uses the subscription",
                "cannot sing, clone a voice, or edit a file",
                "audio generate --prompt",
                "asset send chat-asset:1",
            ] {
                assert!(stdout.contains(text));
            }
        }
    }
}

#[test]
fn invalid_inputs_never_reach_http() {
    for input in [
        json!({"prompt":"x", "seconds":0}),
        json!({"prompt":"x", "seconds":0.11}),
        json!({"prompt":"x", "seconds":180.1}),
        json!({"prompt":"", "seconds":4}),
        json!({"prompt":" ", "seconds":4}),
        json!({"prompt":"音".repeat(4001), "seconds":4}),
        json!({"prompt":"x", "seconds":4, "seed":9007199254740992u64}),
        json!({"prompt":"x", "seconds":4, "tool":"extra"}),
        json!({"prompt":"\u{1}".repeat(4000), "seconds":4}),
        json!({"taskId":"ag_xyz"}),
        json!({"taskId":format!("ag_{}", "A".repeat(32))}),
    ] {
        let name = if input.get("taskId").is_some() {
            "gpt-audio.get"
        } else {
            "gpt-audio.generate"
        };
        let out = Harness::<GptAudio>::get(component())
            .call(name, input)
            .unwrap();
        assert_eq!(out.status, 2, "{}", out.stderr);
        assert!(out.http_calls.is_empty());
    }
    for bytes in [vec![], vec![0xff], vec![b'a'; 4001]] {
        let out = Harness::<GptAudio>::get(component())
            .stdin(bytes)
            .call("gpt-audio.generate", json!({"prompt":"-", "seconds":4}))
            .unwrap();
        assert_eq!(out.status, 2);
        assert!(out.http_calls.is_empty());
    }
}

#[test]
fn command_accepts_input_boundaries_and_requires_a_pipe_for_stdin() {
    for (args, valid) in [
        (
            vec![
                "generate",
                "--prompt",
                &"音".repeat(4000),
                "--seconds",
                "0.1",
                "--seed",
                "9007199254740991",
            ],
            true,
        ),
        (vec!["get", &format!("ag_{}", "a".repeat(32))], true),
        (vec!["generate", "--prompt", "x", "--seconds", "NaN"], false),
        (vec!["generate", "--prompt", "-", "--seconds", "8"], false),
        (vec!["get", "ag_invalid"], false),
        (vec!["voices", "voice_abc"], false),
        (vec!["voices", "--sample"], false),
        (
            vec!["speak", "--voice", "voice_abc", "--seconds", "6", "-"],
            false,
        ),
    ] {
        let words = args.into_iter().map(String::from).collect::<Vec<_>>();
        let output = provider::command::<GptAudio>(&words, false);
        match output {
            CommandRunOutcome::Proposed { .. } => assert!(valid),
            CommandRunOutcome::Failed { error } => {
                assert!(!valid, "{}", error.message);
                assert_eq!(error.code, "usage");
                println!("{}", error.message);
            }
            CommandRunOutcome::Rendered { stderr, .. } => panic!("{stderr}"),
        }
    }
}

#[test]
fn invalid_voice_and_speech_inputs_never_reach_http() {
    let length = "Provide 1 to 8,000 characters of nonblank speech text.";
    let size = "Shorten the input so the escaped request fits in 16 KiB.";
    let id = "Use a voice ID from audio voices, such as voice_abc.";
    let sample = "Use audio voices to list voices or audio voices VOICE --sample to hear one.";
    let speech = |voice: &str, text: &str| json!({"voice":voice,"seconds":6,"text":text});
    for (input, message) in [
        (speech("voice_abc", ""), length),
        (speech("voice_abc", "   "), length),
        (speech("voice_abc", &"a".repeat(8001)), length),
        (speech("voice_abc", &"音".repeat(6000)), size),
        (
            json!({"voice":"voice_abc","seconds":6,"text":"Hi","style":"\n".repeat(8200)}),
            size,
        ),
        (
            json!({"voice":"voice_abc","seconds":0.11,"text":"Hi"}),
            "Use --seconds from 0.1 to 180 in tenths of a second.",
        ),
        (
            json!({"voice":"voice_abc","seconds":6,"text":"Hi","source_state":"extra"}),
            "invalid input: source_state: unknown field",
        ),
        (speech("voice_", "Hi"), id),
        (speech("other_abc", "Hi"), id),
        (speech("voice_音", "Hi"), id),
        (json!({"voice":"voice_a/b","sample":true}), id),
        (json!({"voice":"voice_abc"}), sample),
        (json!({"sample":true}), sample),
    ] {
        let name = if input.get("text").is_some() {
            "gpt-audio.speak"
        } else {
            "gpt-audio.voices"
        };
        let out = Harness::<GptAudio>::get(component())
            .call(name, input)
            .unwrap();
        assert_eq!(out.status, 2, "{}", out.stderr);
        assert!(out.http_calls.is_empty());
        assert_eq!(out.stderr.trim_end(), message);
    }
    for bytes in [vec![], vec![0xff], vec![b'a'; 8001]] {
        let out = Harness::<GptAudio>::get(component())
            .stdin(bytes)
            .call("gpt-audio.speak", speech("voice_abc", "-"))
            .unwrap();
        assert_eq!(out.status, 2);
        assert!(out.http_calls.is_empty());
    }
}
