#!/usr/bin/env bash
set -euo pipefail
umask 077
cd "$(dirname "$(realpath "$0")")"
export PATH="$HOME/.bend/bin:$PATH"

for tool in bend clang ssh curl; do
    if ! command -v "$tool" >/dev/null; then
        echo "Missing $tool" >&2
        exit 1
    fi
done
if ! grep -q 'Bend 2\.0\.41:' <<<"$(bend --help)"; then
    echo 'Install Bend 2.0.41 first' >&2
    exit 1
fi
if ! printf '#include <X11/Xlib.h>\n' | clang -x c -E - >/dev/null; then
    echo 'Install libx11-dev first' >&2
    exit 1
fi

tmp=$(mktemp -d .build.XXXXXX)
trap 'rm -rf "$tmp"' EXIT
bend PROOF.bend --check-only
bend server.bend -o "$tmp/puffer_tel_server"
bend gui.bend -o "$tmp/gui.c"
clang -std=c11 -O3 "$tmp/gui.c" -lpthread -lm -lX11 -ldl -o "$tmp/puffer_tel_gui"
mv -f "$tmp/puffer_tel_server" "$tmp/puffer_tel_gui" .
./puffer_tel_server --init
mkdir -p "$HOME/.local/bin"
ln -sfn "$PWD/puffertel" "$HOME/.local/bin/puffertel"
./puffertel status
echo "Installed $HOME/.local/bin/puffertel"
