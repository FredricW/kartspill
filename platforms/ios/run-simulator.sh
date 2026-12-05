#!/usr/bin/env bash
# Bygger spike-appen for iOS-simulatoren, pakker den som .app og starter den.
# Bruk: platforms/ios/run-simulator.sh [navn på simulator]
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
device="${1:-iPhone 17 Pro}"
app="$root/target/ios-sim/Kartspill.app"

cd "$root"
IPHONEOS_DEPLOYMENT_TARGET=16.0 cargo build --release -p kart-app --target aarch64-apple-ios-sim

rm -rf "$app" && mkdir -p "$app"
cp target/aarch64-apple-ios-sim/release/kart-app "$app/kart-app"
cp platforms/ios/Info.plist "$app/Info.plist"
codesign --force --sign - "$app"

xcrun simctl boot "$device" 2>/dev/null || true
xcrun simctl install "$device" "$app"
xcrun simctl launch --console-pty "$device" no.fredricw.kartspill
