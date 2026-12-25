#!/bin/sh
# Builds the module and lays out what a release holds: dist/eva-core/ (plugin.toml and
# plugin.wasm, ready for the plugins folder) and dist/eva-core-<version>.zip of it.
set -eu
cd "$(dirname "$0")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' plugin.toml)
grep -q "^version = \"$version\"" Cargo.toml || { echo "plugin.toml and Cargo.toml differ on the version" >&2; exit 1; }
# A panic's message names its source file: without the folders of whoever built it (the last
# of these that fits is used).
cargo_home=${CARGO_HOME:-$HOME/.cargo}
export RUSTFLAGS="--remap-path-prefix=$HOME=/home --remap-path-prefix=$PWD=. --remap-path-prefix=$cargo_home=/cargo"
cargo build -q --release --locked --target wasm32-unknown-unknown
if grep -aqF "$HOME" target/wasm32-unknown-unknown/release/marquee_plugin_eva_core.wasm; then
    echo "the module names a folder under $HOME" >&2
    exit 1
fi
rm -rf dist
mkdir -p dist/eva-core
cp plugin.toml dist/eva-core/
cp target/wasm32-unknown-unknown/release/marquee_plugin_eva_core.wasm dist/eva-core/plugin.wasm
(cd dist && zip -qrX "eva-core-$version.zip" eva-core)
ls -l dist/eva-core "dist/eva-core-$version.zip"
