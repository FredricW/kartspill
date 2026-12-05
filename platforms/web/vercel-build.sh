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
# rust-toolchain.toml bestemmer versjonen og målene.
rustup toolchain install

if ! command -v trunk >/dev/null; then
  tools="$PWD/target/tools"
  mkdir -p "$tools"
  curl -sSfL "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-$(uname -m)-unknown-linux-musl.tar.gz" \
    | tar -xz -C "$tools"
  PATH="$tools:$PATH"
fi

cd platforms/web
trunk build --release
