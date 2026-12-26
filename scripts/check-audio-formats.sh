#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export FL_AUDIO_FIXTURES
FL_AUDIO_FIXTURES="$(mktemp -d)"
trap 'rm -rf -- "$FL_AUDIO_FIXTURES"' EXIT
for format in wav mp3 flac ogg m4a; do
    ffmpeg -nostdin -loglevel error -f lavfi -i 'sine=frequency=500:duration=1' "$FL_AUDIO_FIXTURES/tone.$format"
done
cargo test --locked --workspace -- --include-ignored
