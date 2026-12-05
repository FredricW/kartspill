#!/usr/bin/env bash
# Bygger web-versjonen på Vercel, der verken Rust eller trunk finnes fra før.
# Lokalt bruker du `just web`.
set -euo pipefail

TRUNK_VERSION=0.22.2

cd "$(dirname "$0")/../.."

if ! command -v cargo >/dev/null; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
  . "$HOME/.cargo/env"
fi
# rust-toolchain.toml bestemmer versjonen. Bare wasm-målet trengs her.
rustup target add wasm32-unknown-unknown

if ! command -v trunk >/dev/null; then
  curl -sSfL "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-$(uname -m)-unknown-linux-gnu.tar.gz" \
    | tar -xz -C "$HOME/.cargo/bin"
fi

cd platforms/web
trunk build --release
