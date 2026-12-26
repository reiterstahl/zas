#!/usr/bin/env bash
# Compila Zas en una Mac y arma dist/Zas.app, con firma local.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --release -p zas-mac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=dist/Zas.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp arte/zas.icns "$app/Contents/Resources/"
cp target/release/zas-mac "$app/Contents/MacOS/Zas"
sed "s/VERSION/$version/" tools/mac/Info.plist >"$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
