# Observatory (PufferTel)

> **Define → Run → Observe → Document → Publish**

Zero-overhead binary telemetry (`PUF1`), formally verified **Bend 2** ingest/storage/checkpoint/eval hub, automatic SSH box pullers, and a 120 FPS native GPU **Rune** desktop + WASM UI (**Observatory**) for PufferLib 5.0 RL research.

## Quick Start (WSL2 / Linux)

```bash
./setup.sh            # checks Bend 2.0.41 proofs, builds puffer_tel_server + puffer_tel_gui, links ~/.local/bin/puffertel
puffertel start       # starts hub on http://127.0.0.1:8420 + all configured SSH box pullers
puffertel status      # shows hub + live puller status for every configured box
puffertel add-box <NAME> <USER@HOST> <SSH_PORT> <REMOTE_PUF_DIR> [SSH_KEY]
puffertel rune        # launches Observatory (native Windows Observatory.exe on WSL2)
puffertel build-win   # builds native Windows Observatory.exe into %LOCALAPPDATA%\Observatory
```

## Repository Layout
- `server.bend`, `store.bend`, `wire.bend`, `puf1.bend`, `mipmap.bend`, `security.bend`, `LAWS.bend`, `PROOF.bend` — formally verified Bend 2.0.41 telemetry hub & SSH puller (`effs/posix.c` is 72 lines of POSIX FFI)
- `rune_ui/` — native GPU + WASM **Observatory** UI built with `anomalyco/rune`
- `ui/` — zero-build HTML/WebGPU fallback browser UI
- `tunnel/` — optional Cloudflare Quick Tunnel / Named Tunnel sharing helpers
- `puffertel` — agent-first CLI managing hub, boxes, runs, experiments, views, and reports
- `docs/NORTH_STAR.md` — end-to-end research harness design
- `skills/puffertel/SKILL.md` — coding-agent skill for driving `puffertel`

## License
Source-available: free for personal, academic, and non-commercial research use. Exclusive commercial and hosted-service rights are granted to **FelixAllistar**, **Joseph Suarez**, and **Puffer AI**. See [LICENSE](LICENSE).
