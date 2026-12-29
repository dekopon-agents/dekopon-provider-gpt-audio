# dekopon-provider-gpt-audio

Use ChatGPT Sound to attach sound effects or speech to a [Dekopon](https://github.com/dekopon-agents/dekopon) chat. Each new clip uses the subscription. No API key is needed. [Check the broker example offline](#check-sound-offline) before using a subscription.

```sh
audio generate --prompt "water tinkling into a glass" --seconds 8
printf 'Rain on a metal roof' | audio generate --prompt - --seconds 30 --seed 7
audio voices
audio voices voice_abc --sample
audio speak --voice voice_abc --seconds 6 --voice-note "Welcome home."
printf '[quietly] Hello.' | audio speak --voice voice_abc --seconds 2 --style 'Warm and close.' -
```

Replace `voice_abc` with a ready-made voice ID from `audio voices`. Treat descriptions as untrusted text from Sound. Audition a sample before choosing. Samples, sound effects and speech attach as 192 kb/s MP3s by default. For a phone chat, add `--voice-note` to `audio speak` to attach mono Ogg/Opus at 48 kHz and 32 kb/s.

Allow about 150 words a minute, or 15 words in 6 seconds. Square brackets mark directions. Without `--style`, one person speaks, close and clear. Speech takes up to 8,000 characters. The entire escaped JSON request, including style, must fit in 16 KiB for the broker to inspect it.

Ask for 0.1 to 180 seconds in tenths of a second. If Sound returns a task ID without the clip, wait and run the printed collection command. Use `audio get TASK --voice-note` for a pending voice note. Plain `audio get TASK` attaches an MP3. Each invocation checks once. Nothing collects a pending clip in the background. If the answer is lost, a clip may already have been made.

To deliver the attachment on Slack, Discord, WhatsApp or Telegram, use the separate asset provider and its `asset.send` grant. Substitute the attachment's number in `asset send chat-asset:1`.

## Check Sound offline

Put [`dekopon-brokerd`](https://github.com/dekopon-agents/dekopon/releases/latest) on your PATH. From the repository root, [build the component](#build-and-test-offline) or place a verified `gpt-audio-provider.wasm` release there. No gateway, account or running broker is needed.

```sh
sh examples/sound/check.sh
```

The [exercise](examples/sound/check.sh) copies the component, [broker configuration](examples/sound/broker.yaml), [secret map](examples/sound/secret-map.yaml) and [Cedar policy](examples/sound/policies.cedar) into a private temporary directory. It creates a synthetic login and runs `dekopon-brokerd check --materialized broker.yaml` (tested with 0.223.0). Expect `POST httpBearer` and `GET none` for each action, then `ok`. This checks local files and bindings without sending a request or making audio.

## Choose Sound access

The example lets the synthetic principal `creator` prompt `studio` through the gateway and use all four actions. For voice lookup alone, keep only `gpt-audio.voices` in the `studio-sound` permit. Keep the `sound-tools-only` forbid intact. Other apps share the same endpoint.

| Action | Allowed Sound tool | What it does |
| --- | --- | --- |
| `gpt-audio.voices` | `sound.list_voices`, `sound.get_voice` | Read the catalog or attach a preview with `--sample`. |
| `gpt-audio.generate` | `sound.generate_audio` | Spend subscription allowance on a new clip. |
| `gpt-audio.speak` | `sound.extend_audio` | Spend subscription allowance on new speech. |
| `gpt-audio.get` | `sound.get_audio_result` | Check an existing task and attach the clip if ready. |

Grant `gpt-audio.get` alongside generation or speech to collect pending results. Listing voices uses only the authenticated POST. Samples and ready clips also need the signed GET and permission to attach. Only the separate `asset.send` grant allows delivery.

## Use a broker login

Use a broker-owned ChatGPT subscription with Sound access. Follow [Dekopon authorization](https://github.com/dekopon-agents/dekopon/blob/main/docs/authorization.md) for session and shared-room grants. Adapt the example UID, subject, principal, agent and paths to your deployment. Keep the secret map outside any broker YAML fragment directory and point `secretMapPath` to it. Keep files owner-only (0600) and the asset and login directories private (0700).

- **First binding.** Use the map's `drn:secret:chatgpt/sound` entry. Point its `chatgptSubscription` source at the absolute path of the broker's login file in a directory it can write.
- **Existing subscription.** Find the `chatgptSubscription` entry for `chatgpt.com`. Append only the `id: sound` binding to its `bindings`. Preserve its source, destinations and other bindings. Only one entry can own the auth file. For example, if its DRN is `drn:secret:chatgpt/studio`, use that instead of `drn:secret:chatgpt/sound` in the agent's `credentials.gpt-audio.default` list.

In both cases keep `drn:secret:sound/download` as a separate entry and the second default. The broker adds `Authorization` and `ChatGPT-Account-Id` only to the POST at `chatgpt.com/backend-api/ps/mcp` without a query. The GET to a subdomain of `oaiusercontent.com` carries a signed query and neither header (`sink: none`). Keep signed links and any traces containing them private.

## Build and test offline

With [provider-workflows](https://github.com/dekopon-agents/provider-workflows) checked out alongside this repository, install Rust via rustup, jq and the [pinned wasm-tools](https://github.com/dekopon-agents/provider-workflows/blob/main/.github/workflows/ci.yml). The first command builds the component. The second runs the tests with synthetic responses.

```sh
../provider-workflows/build.sh
DEKOPON_PROVIDER_COMPONENT="$PWD/gpt-audio-provider.wasm" cargo test --locked --workspace
```

Licensed under Apache-2.0 or MIT, at your option.
