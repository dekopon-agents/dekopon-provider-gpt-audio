# dekopon-provider-gpt-audio

Use ChatGPT Sound to attach sound effects or speech to a [Dekopon](https://github.com/dekopon-agents/dekopon) chat. Each new clip uses the subscription. No API key is needed.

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

## Broker setup

Use a broker that supports wildcard HTTPS subdomains. Install the verified `gpt-audio-provider.wasm` release in the broker's providers directory. Merge the following into an existing deployment. Replace the example principal, agent and paths. Keep the broker's asset directory private (0700) and its configuration and login files owner-only (0600).

In `broker.yaml`, allow two requests per invocation and 40 MiB of responses for the tool reply and stereo WAV. Give all four capabilities enough fuel to encode the WAV.

```yaml
providers:
  - providers/gpt-audio-provider.wasm
secretMapPath: secret-map.yaml
policiesPath: policies.cedar
assets:
  rootPath: /var/lib/dekopon/assets
  maxInFlightBytes: 67108864
hostLimits:
  maxHttpResponseBytes: 41943040
  maxTimeoutMs: 240000
  maxMemoryBytes: 536870912
  maxTotalMemoryBytes: 536870912
  fuelByCapability:
    gpt-audio.generate: 100000000000
    gpt-audio.get: 100000000000
    gpt-audio.voices: 100000000000
    gpt-audio.speak: 100000000000
capabilities:
  gpt-audio:
    constraints:
      timeoutMs: 240000
      http:
        allowedHosts: [chatgpt.com, "*.oaiusercontent.com"]
        allowedMethods: [POST, GET]
        maxRequests: 2
        maxRequestBytes: 24576
        maxResponseBytes: 41943040
      asset: { attach: true }
    capabilities:
      gpt-audio.generate: {}
      gpt-audio.get: {}
      gpt-audio.voices: {}
      gpt-audio.speak: {}
agents:
  studio:
    credentials:
      gpt-audio:
        default: ["drn:secret:chatgpt/sound", "drn:secret:sound/download"]
```

Use the broker's ChatGPT subscription login with Sound access. If needed, create one with `dekopon-gatewayd auth chatgpt login --auth-file /var/lib/dekopon/sound.json`. If it already has a secret-map entry, add the first binding to that entry and use its DRN above.

In `secret-map.yaml`, bind the login only to the exact POST path. The second entry permits a GET with a signed query and no credential. Signed links can appear in the broker's request trace. Treat that trace as private.

```yaml
apiVersion: dekopon.dev/secret-map/v1alpha1
mapRevision: sound
secrets:
  - drn: drn:secret:chatgpt/sound
    source: { kind: chatgptSubscription, authFile: /var/lib/dekopon/sound.json }
    destinations: [chatgpt.com]
    bindings:
      - id: sound
        capabilities: [gpt-audio.generate, gpt-audio.get, gpt-audio.voices, gpt-audio.speak]
        sink: httpBearer
        allowedHosts: [chatgpt.com]
        allowedMethods: [POST]
        allowedPaths: [{ match: exact, path: /backend-api/ps/mcp }]
        allowQuery: false
  - drn: drn:secret:sound/download
    destinations: ["*.oaiusercontent.com"]
    bindings:
      - id: sound-download
        capabilities: [gpt-audio.generate, gpt-audio.get, gpt-audio.voices, gpt-audio.speak]
        sink: none
        allowedHosts: ["*.oaiusercontent.com"]
        allowedMethods: [GET]
        allowedPaths: [{ match: segmentPrefix, path: / }]
        allowQuery: true
```

Add both rules to `policies.cedar`. The endpoint also serves other connected apps. Limit each action to the tools it needs. Listing and sampling are reads. Only `gpt-audio.speak` may submit speech with `sound.extend_audio`.

```cedar
@id("studio-sound")
permit(principal == Dekopon::Principal::"creator",
       action in [Dekopon::Action::"gpt-audio.generate", Dekopon::Action::"gpt-audio.get",
                  Dekopon::Action::"gpt-audio.voices", Dekopon::Action::"gpt-audio.speak"],
       resource == Dekopon::Provider::"gpt-audio")
when { context.via == "dekopon-gatewayd" && context.agent == "studio" };

@id("sound-tools-only")
forbid(principal,
       action in [Dekopon::Action::"gpt-audio.generate", Dekopon::Action::"gpt-audio.get",
                  Dekopon::Action::"gpt-audio.voices", Dekopon::Action::"gpt-audio.speak"],
       resource)
when { context has request }
unless {
  (context.request.method == "GET" && context.request.url.host like "*.oaiusercontent.com")
  || (context.request.method == "POST"
      && context.request.url.host == "chatgpt.com"
      && context.request.url.path == "/backend-api/ps/mcp"
      && context.request has body
      && context.request.body.method == "tools/call"
      && ((action == Dekopon::Action::"gpt-audio.generate"
           && context.request.body.params.name == "sound.generate_audio")
          || (action == Dekopon::Action::"gpt-audio.get"
              && context.request.body.params.name == "sound.get_audio_result")
          || (action == Dekopon::Action::"gpt-audio.voices"
              && (context.request.body.params.name == "sound.list_voices"
                  || context.request.body.params.name == "sound.get_voice"))
          || (action == Dekopon::Action::"gpt-audio.speak"
              && context.request.body.params.name == "sound.extend_audio")))
};
```

Run `dekopon-brokerd check --materialized broker.yaml`, restart the broker and allow `audio` in the agent's instructions. See [Dekopon authorization](https://github.com/dekopon-agents/dekopon/blob/main/docs/authorization.md) for session and shared-room grants.

## Build and test offline

With [provider-workflows](https://github.com/dekopon-agents/provider-workflows) checked out alongside this repository and its pinned wasm-tools installed, run the component tests with synthetic responses.

```sh
../provider-workflows/build.sh
DEKOPON_PROVIDER_COMPONENT="$PWD/gpt-audio-provider.wasm" cargo test --locked --workspace
```

Licensed under Apache-2.0 or MIT, at your option.
