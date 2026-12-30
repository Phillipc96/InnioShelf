#!/bin/sh
set -eu
cd /src
test -f /qa/fixture.py && test -f /qa/transfer.py
if test -e /media/internal/music; then
    echo "Run in a fresh test container with no device storage mounted." >&2
    exit 1
fi
mkdir -p /media/internal/music
cargo test --workspace --locked --offline --no-fail-fast -- --test-threads=1
openssl req -x509 -newkey rsa:2048 -nodes -keyout /tmp/local.key -out /tmp/local.crt -days 1 -subj /CN=localhost -addext subjectAltName=DNS:localhost 2>/dev/null
export CURL_CA_BUNDLE=/tmp/local.crt
python3 /qa/fixture.py &
books_pid=$!
python3 /qa/transfer.py &
transfer_pid=$!
trap 'kill "$books_pid" "$transfer_pid" 2>/dev/null || true' EXIT
sleep 1
cargo test --locked --offline -p reborn --bin reborn fixture_ -- --ignored --test-threads=1
