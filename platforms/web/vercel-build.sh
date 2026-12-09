#!/usr/bin/env bash
# Bygger web-versjonen på Vercel, der trunk ikke finnes fra før.
# Lokalt bruker du `just web`.
set -euo pipefail

TRUNK_VERSION=0.22.2

cd "$(dirname "$0")/../.."

# Vercel tar vare på node_modules mellom byggene, og ingenting annet. Derfor
# ligger det cargo har bygd og trunk der, så bare våre egne crates bygges på
# nytt.
cache="$PWD/node_modules/.cache/kartspill"
export CARGO_TARGET_DIR="$cache/target"
# Bygget som sendes ut kompileres i ett, ikke inkrementelt.
export CARGO_INCREMENTAL=0
mkdir -p "$cache"

# Nye avhengigheter eller ny kompilator gjør det gamle ubrukelig. Da slettes
# det, så lageret ikke vokser over grensen til Vercel på 1 GB.
key="$(cat Cargo.lock rust-toolchain.toml | sha256sum | cut -d' ' -f1)"
if [ "$(cat "$cache/key" 2>/dev/null)" != "$key" ]; then
  rm -rf "$CARGO_TARGET_DIR" "$cache/key"
fi

if ! command -v cargo >/dev/null; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
  . "$HOME/.cargo/env"
fi
# rust-toolchain.toml bestemmer versjonen og målene.
rustup toolchain install

trunk="$cache/trunk-$TRUNK_VERSION"
if [ ! -x "$trunk/trunk" ]; then
  rm -rf "$cache"/trunk-* && mkdir -p "$trunk"
  curl -sSfL "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-$(uname -m)-unknown-linux-musl.tar.gz" \
    | tar -xz -C "$trunk"
fi

(cd platforms/web && "$trunk/trunk" build --release)
echo "$key" > "$cache/key"
