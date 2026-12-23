#!/usr/bin/env bash
set -euo pipefail
umask 077
cd "$(dirname "$(realpath "$0")")"
export PATH="$HOME/.blood/bin:$HOME/.bend/bin:$PATH"

for tool in blood ssh curl; do
    if ! command -v "$tool" >/dev/null; then
        echo "Missing $tool" >&2
        exit 1
    fi
done

tmp=$(mktemp -d .build.XXXXXX)
trap 'rm -rf "$tmp"' EXIT
(
    cd blood_hub
    blood check
    blood test
    blood build blood_hub.main -o "$PWD/../$tmp/puffer_tel_server"
)
mv -f "$tmp/puffer_tel_server" .
./puffer_tel_server --init
mkdir -p "$HOME/.local/bin"
ln -sfn "$PWD/puffertel" "$HOME/.local/bin/puffertel"
./puffertel status
echo "Installed $HOME/.local/bin/puffertel"
