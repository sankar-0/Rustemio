#!/bin/bash
# Builds the torrent engine for the phone and for the simulator: bash engine.sh [target…]
set -e
cd "$(dirname "$0")/engine"
export IPHONEOS_DEPLOYMENT_TARGET=16.0
for t in "${@:-aarch64-apple-ios aarch64-apple-ios-sim}"; do for x in $t; do rustup target add "$x"; cargo build --release --lib --target "$x"; done; done
