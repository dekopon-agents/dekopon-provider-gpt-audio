#!/bin/sh
set -eu
umask 077

example=$(dirname "$0")
work=$(mktemp -d /tmp/sound.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
mkdir "$work/providers" "$work/assets"
mkdir -m 0710 "$work/run"
cp gpt-audio-provider.wasm "$work/providers/"
cp "$example/broker.yaml" "$example/policies.cedar" "$work/"
root=$(cd "$work" && pwd -P)
sed "s|/var/lib/dekopon|$root|g" "$example/secret-map.yaml" > "$work/secret-map.yaml"

cd "$work"
payload=$(printf '%s' '{"https://api.openai.com/auth":{"chatgpt_account_id":"acct-fixture"}}' |
    base64 | tr -d '=\n' | tr '/+' '_-')
printf '{"version":1,"access":"header.%s.fixture","refresh":"fixture","expiresAt":4102444800000,"accountId":"acct-fixture"}\n' \
    "$payload" > sound.json

dekopon-brokerd --version
dekopon-brokerd check --materialized broker.yaml
