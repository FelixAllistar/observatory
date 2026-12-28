# Observatory (PufferTel)

> **Define → Run → Observe → Document → Publish**

Zero-overhead binary telemetry (`PUF1`), **100% Blood** single-binary hub + CLI + Zstd archive + SSH box puller (`puffertel`), and a 120 FPS native GPU **Rune** desktop + WASM UI (**Observatory**) for PufferLib 5.0 RL research. Zero bash, zero Python.

## Quick Start (WSL2 / Linux)

```bash
# Build the single pure-Blood `puffertel` binary (hub + CLI + puller + Zstd compaction)
cd blood_hub && blood build blood_hub.main -o ../puffertel && cd ..
mkdir -p ~/.local/bin && ln -sfn "$PWD/puffertel" ~/.local/bin/puffertel

puffertel start       # starts hub on http://127.0.0.1:8420 + all configured SSH box pullers
puffertel status      # shows hub + live puller status for every configured box
puffertel add-box <NAME> <USER@HOST> <SSH_PORT> <REMOTE_PUF_DIR> [SSH_KEY]
puffertel rune        # launches Observatory (native Windows Observatory.exe on WSL2)
puffertel build-win   # builds native Windows Observatory.exe into %LOCALAPPDATA%\Observatory
```

## Repository Layout
- `blood_hub/` — **100% Blood** single binary (`puffertel`): PUF1 ingest, mmap + Zstd (`PTZ1`) journal, HTTP/Unix-socket server, SSH box pullers, and all CLI commands (`start`, `stop`, `status`, `compact`, `delete-run`, `query`, `config`, `view`, `exp`, `report`, `launch`, `export`, `rune`, `build-win`, `share`, `demo`)
- `rune_ui/` — native GPU + WASM **Observatory** UI built with `anomalyco/rune`
- `ui/` — zero-build HTML/WebGPU fallback browser UI
- `tunnel/` — optional Cloudflare Named Tunnel config example & docs
- `docs/NORTH_STAR.md` — end-to-end research harness design
- `skills/puffertel/SKILL.md` — coding-agent skill for driving `puffertel`

## License
Source-available: free for personal, academic, and non-commercial research use. Exclusive commercial and hosted-service rights are granted to **FelixAllistar**, **Joseph Suarez**, and **Puffer AI**. See [LICENSE](LICENSE).
