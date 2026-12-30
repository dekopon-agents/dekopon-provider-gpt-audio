# ChatGPT Sound for Dekopon

The `audio` command lets a [Dekopon](https://github.com/dekopon-agents/dekopon) agent make sound effects
or speech with your ChatGPT subscription and attach them to a chat. It needs no API key.

```sh
audio generate --prompt "water tinkling into a glass" --seconds 8
audio voices                       # Replace ID below with a listed voice ID.
audio speak --voice ID --seconds 6 --voice-note "Welcome home."
```

For pending clips and the send command, see `audio --help`. Sending a clip requires the
[asset](https://github.com/dekopon-agents/dekopon-provider-asset) plugin and its `asset.send` grant.

## Try the config

[`examples/sound`](examples/sound) grants one person's agent every `audio` command.
With [`dekopon-brokerd`](https://github.com/dekopon-agents/dekopon/releases/latest) on your path,
check it offline with a made-up login. No gateway, account or running broker needed.

```sh
git clone --depth 1 https://github.com/dekopon-agents/dekopon-provider-gpt-audio
cd dekopon-provider-gpt-audio
url=https://github.com/dekopon-agents/dekopon-provider-gpt-audio/releases/latest/download/gpt-audio-provider.wasm
curl -fsSLO "$url" && curl -fsSLO "$url.sha256" &&
shasum -a 256 -c gpt-audio-provider.wasm.sha256 && sh examples/sound/check.sh
```

It ends in `ok`.

## Use your own

Use a broker-owned ChatGPT subscription with Sound access. For session and shared-room grants, see
[Dekopon authorization](https://github.com/dekopon-agents/dekopon/blob/main/docs/authorization.md).

1. **Adapt** [`broker.yaml`](examples/sound/broker.yaml), [`secret-map.yaml`](examples/sound/secret-map.yaml)
   and [`policies.cedar`](examples/sound/policies.cedar) to your gateway UID, subject, principal, agent and paths.
   Set broker ownership and mode 0600 on all three.
   If your broker loads a directory of YAML files, put `policies.cedar` inside and omit `policiesPath`.
   Use absolute paths outside that directory for `secretMapPath`, `socketPath` and `assets.rootPath`.
   Give `assets.rootPath` a dedicated broker-owned directory (0700).
   **The broker empties it at startup.**
2. **Choose a login.** If the broker already has a `chatgptSubscription` entry for `chatgpt.com`, append
   only the `sound` binding. A login file can belong to only one entry.
   Otherwise, as the broker's user, create a login directory (0700) and run
   `dekopon-gatewayd auth chatgpt login --auth-file FILE`. Use an absolute path inside that directory
   for both `FILE` and `authFile`.
   Put the entry's DRN first in `credentials.gpt-audio.default`.
3. **Keep `drn:secret:sound/download` as a separate entry and the second default.** It lets the plugin
   fetch the finished clip without sending your login.
4. **[Install](https://dekopon-agents.github.io/providers/ship/#install)
   `ghcr.io/dekopon-agents/provider-gpt-audio` by its digest.** Replace `providers:` in a single
   `broker.yaml` with `providerSet: {lockPath: providers.lock.yaml, storePath: store}`.
   For a configuration directory, put the provider set, lock and store in its parent directory and replace
   `providers:` with `providerSet: {lockPath: ../providers.lock.yaml, storePath: ../store}`.

For voice lookup and samples only, leave just `gpt-audio.voices` in the `studio-sound` permit.
Grant `gpt-audio.get` alongside generation or speech so the agent can collect pending clips.

## What it leaves open

- **Every new clip uses your subscription's allowance.** This plugin sets no quota.
  Even if the reply is lost, Sound may have made the clip.
- **Other ChatGPT apps share the same address.** Keep `sound-tools-only` intact to block access to them.
- **Anyone with a clip's download link can open it.** Keep links and traces containing them private.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you choose.

Report a security hole
[privately, in the main repository](https://github.com/dekopon-agents/dekopon/security/advisories/new),
not in a public issue.
