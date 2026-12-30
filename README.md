# Observatory

**Real-time RL telemetry, experiment tracking, and live run inspection for PufferLib 5.0.**

Observatory replaces slow browser dashboards and fragile log scripts with a **100% pure-Blood** single-binary telemetry hub (`puffertel`) and a **120 FPS native GPU desktop & WebAssembly UI** built with `anomalyco/rune`. Zero Python, zero bash, zero cloud lock-in, and zero remote agents required on your GPU boxes.

![Observatory Overview — Active Fleet & Experiment DAG](docs/screenshots/overview.png)

---

## What Observatory Does

- **Zero-Overhead Binary Telemetry (`PUF1`):** Trainers emit compact binary frames (`RUN_START`, `SCHEMA`, `METRICS`, `CKPT`, `EVAL_FRAME`, `RUN_END`) to a local Unix socket or `.puf` files — never blocking the training loop.
- **Agentless Remote GPU Monitoring:** Point `puffertel` at any Vast.ai, RunPod, or Linux box over SSH. A multiplexed OpenSSH `ControlMaster` puller tails remote `.puf` files automatically with zero setup on the remote host.
- **Experiment DAG & Research Journal:** Track ablations, branches, hypotheses, hyperparameter diffs, and outcomes per environment directly alongside your live runs — managed cleanly from the CLI or by coding agents.
- **Hot-Reloading ViewSpec IR Dashboards:** Define global, per-environment, or per-run layouts (KPI strips, curated 2×3 curve grids, note banners, Ghost Baseline overlays, and live threshold alerts) in JSON and watch Observatory update live with zero restarts.
- **Constellation Pareto & Lineage View:** Compare sweeps and fine-tune chains across score, wall-clock cost, steps, and hyperparameters with automatic Pareto frontiers and parent-checkpoint lineage arrows.
- **Eval & Autopsy Integration:** Stream live eval frames or attach structured JSON/Markdown autopsy reports directly to any run.
- **Crash-Safe Storage & Cryptographic Backups:** CRC32C-checksummed live segments (`PTJ2`), lossless copy-on-write Zstd archives (`PTZ2`), exclusive store locking, and BLAKE3-verified immutable snapshots (`puffertel backup` / `restore`).

| Inspect — Hero Chart, ViewSpec KPIs & Multi-Run Metrics Wall | Curves — 2×3 Multi-Metric Grid |
| :---: | :---: |
| ![Observatory Inspect](docs/screenshots/inspect.png) | ![Observatory Curves](docs/screenshots/curves.png) |

| Experiment Journal — Hypothesis, Toggles, Results & Milestone Notes | Constellation — Pareto Frontier & Model Lineage |
| :---: | :---: |
| ![Observatory Experiment Journal](docs/screenshots/journal.png) | ![Observatory Constellation](docs/screenshots/constellation.png) |

---

## Quick Start

### Prerequisites
- **Blood** (`v0.0.27+`) — [anomalyco/blood](https://github.com/anomalyco/blood)
- **Rust / Cargo** — for compiling the native GPU UI (`rune_ui`)
- **OpenSSH** — only needed if pulling runs from remote GPU servers

### 1. Build and install `puffertel`

```bash
git clone https://github.com/FelixAllistar/observatory.git
cd observatory

# Build the single pure-Blood binary (hub + CLI + SSH puller + Zstd compaction + backups)
cd blood_hub && blood build blood_hub.main -o ../puffertel && cd ..
mkdir -p ~/.local/bin && ln -sfn "$PWD/puffertel" ~/.local/bin/puffertel
```

### 2. Start the local hub

```bash
puffertel start
puffertel status
```

This starts the local hub on `http://127.0.0.1:8420`, initializes `~/.config/puffertel/config` with fresh random admin/read tokens, and restores any previously configured SSH box pullers.

### 3. Enable telemetry in your PufferLib training run

In your training config (or CLI flags), enable telemetry:

```ini
[base]
telemetry = auto
```

- **Local runs** stream directly to `/tmp/puffer_tel.sock` (or write `.puf` files into `~/.local/share/puffertel/puf`).
- **Remote runs** simply write `.puf` files to their local `logs/puf` directory — no agent or tunnel is needed on the training machine.
- For quick throwaway smoke tests, pass `--base.telemetry=''` so they don't clutter your run list.

### 4. Connect a remote GPU box (optional)

```bash
puffertel add-box my_5090 root@1.2.3.4 22222 /workspace/my_repo/logs/puf ~/.ssh/id_ed25519
puffertel status
```

`puffertel` immediately spawns a detached multiplexed SSH puller for `my_5090` and begins streaming every `.puf` run into your local hub.

### 5. Launch Observatory

```bash
# Linux / WSL2 (on WSL2, launches native Windows Observatory.exe if built)
puffertel rune

# On WSL2, build/update the native Windows GPU binary into %LOCALAPPDATA%\Observatory:
puffertel build-win
```

### 6. Try it with sample data (optional)

If you don't have a live run yet, generate synthetic Craftax/NetHack runs and remove them cleanly afterward:

```bash
puffertel demo --runs 4 --steps 40
puffertel clear-demo
```

---

## Architecture & How Everything Works

```mermaid
flowchart LR
    subgraph Remote["Remote GPU Boxes (Vast / Cloud / Local)"]
        T1["PufferLib 5.0 Trainer\n(C99 PUF1 binary writer)"]
        P1["logs/puf/*.puf\n(append-only binary stream)"]
        T1 -->|"non-blocking write\n(zero training overhead)"| P1
    end

    subgraph LocalTrainer["Local Trainer (Optional)"]
        T2["Local PufferLib 5.0"]
    end

    subgraph Host["Local Machine — Single Pure-Blood Binary (puffertel)"]
        PULL["SSH ControlMaster Pullers\n(1 detached worker per box,\ngeneration-aware offset tracking)"]
        HUB["HTTP + Unix Socket Hub\n(127.0.0.1:8420 · Auth + SecureMap)"]
        STORE["Storage Engine\nPTJ2 CRC32C Live Journal\n+ PTZ2 Copy-on-Write Zstd Archive"]
        META["Research State\nexperiments.json · views/\nreports/ · boxes.conf"]
        BAK["Cryptographic Backups\nBLAKE3 Manifests + Atomic Restore"]

        PULL -->|"POST /ingest/puf1\n(ack after fsync + read-back)"| HUB
        HUB <--> STORE
        HUB <--> META
        STORE <--> BAK
        META <--> BAK
    end

    subgraph Clients["Clients & Interfaces"]
        UI["Observatory Desktop / WASM\n(Rust + anomalyco/rune GPU UI)"]
        CLI["puffertel CLI & Coding Agents\n(query · config · exp · view · backup)"]
        SHARE["Cloudflare Quick Tunnel\n(optional puffertel share)"]
    end

    P1 -.->|"multiplexed SSH\n(no remote daemon)"| PULL
    T2 -->|"AF_UNIX /tmp/puffer_tel.sock"| HUB
    HUB <-->|"PFS1 / PFS2 binary curves\n+ JSON metadata"| UI
    HUB <-->|"HTTP / local store lock"| CLI
    HUB -.->|"--require-auth"| SHARE
```

### How Data Flows End to End

1. **Non-blocking binary capture (`PUF1`):**
   Every training tick packs step, uptime, epoch, and float metrics into a tiny framed binary record (`PUF1`). Writing to a `.puf` file or non-blocking Unix socket adds negligible overhead and never pauses CUDA training if the hub is offline.
2. **Generation-aware remote pull (`ControlMaster` SSH):**
   For each box in `~/.config/puffertel/boxes.conf`, `puffertel` keeps one detached puller running over a persistent multiplexed SSH connection. The puller persists both the byte offset and the BLAKE3 digest of each file's `RUN_START` frame in `ssh_offsets/`:
   - Network drops and hub restarts simply resume from the last durably acknowledged byte.
   - Multi-megabyte `EVAL_FRAME` payloads are assembled cleanly across bounded reads.
   - Restarting a run with the same `run_id` is detected automatically via file shrink or start-frame digest change.
3. **Crash-safe storage (`PTJ2` + `PTZ2`):**
   - Incoming frames are validated completely, written as CRC32C-checksummed `PTJ2` records, synced (`fsync`), and read back before memory is updated or `200 OK` is returned to the puller.
   - `puffertel compact` and `puffertel delete-run` acquire an exclusive store lock, create and verify a BLAKE3 pre-mutation safety backup, build a new CRC32C-verified `PTZ2` Zstd archive off to the side (copy-on-write), replay-verify the exact logical store digest, and atomically swap it into place.
   - On startup, strict recovery detects uncommitted torn tails without ever silently truncating committed history.
4. **Fast binary serving (`PFS1` / `PFS2`):**
   The hub serves downsampled `[x, min, max, mean]` envelopes in packed binary (`PFS1` for multi-run charts, `PFS2` for all metrics of a focused run in one request), keeping chart rendering instant even with hundreds of multi-billion-step runs.
5. **Native GPU UI & hot-reloading ViewSpec IR:**
   Observatory renders charts, sparklines, the Experiment DAG, and the Constellation Pareto canvas on the GPU via `rune`. ViewSpec files in `~/.config/puffertel/views/{global.json, envs/<env>.json, runs/<run>.json}` hot-reload live so you (or your coding agent) can change KPI strips, curve panels, Ghost Baselines, notes, and threshold alerts without restarting the app.
6. **Optional remote sharing (`puffertel share`):**
   By default, the hub binds strictly to `127.0.0.1` and verifies peer loopback addresses via `getpeername`. Running `puffertel share` restarts the hub with mandatory token authentication (`--require-auth --share`), strict `Origin` checks, and exposes it over a temporary Cloudflare Quick Tunnel with separate read-only and admin tokens.

---

## Everyday CLI Reference

```bash
# Hub & Boxes
puffertel start | stop | status | logs
puffertel add-box <NAME> <USER@HOST> <PORT> <REMOTE_PUF_DIR> [SSH_KEY]
puffertel remove-box <NAME>
puffertel boxes
puffertel token
puffertel share

# Observatory UI
puffertel rune [--wsl]                 # launch native Observatory UI
puffertel build-win                    # build Windows Observatory.exe from WSL2

# Queries & Deterministic Config Derivation
puffertel query runs [--env craftax] [--json]
puffertel query metrics <run_id_or_hash> [--json]
puffertel query env/score <run1> [run2 ...] [--x steps|uptime|epoch] [--at 1B,2B,4B] [--json]
puffertel query verify
puffertel config show <run_or_ini> [--section train]
puffertel config diff <parent_run_or_ini> <child_run_or_ini>
puffertel config derive <parent_run_or_ini> <out.ini> --run-id <ID> --set train.lr=5e-5

# Experiment DAG, ViewSpec Dashboards & Autopsy Reports
puffertel exp add|branch|update|show|delete|list|tree ...
puffertel view init | list | set <global|env:NAME|run:ID> <spec.json>
puffertel view baseline <global|env:NAME|run:ID> <run_or_hash|none>
puffertel report attach <run_id_or_hash> <report.json|md>
puffertel report show <run_id_or_hash>

# Remote Launch & Publish Export
puffertel launch <box> --cmd "<train cmd>" [--config out.ini] [--workdir /dir]
puffertel export [--env craftax] [--out ./bundle_dir]

# Compaction, Safe Deletion & Cryptographic Backups
puffertel compact
puffertel delete-run <hash_prefix_or_unique_id>
puffertel backup create [--dest DIR] [--reason TAG]
puffertel backup list [--dest DIR]
puffertel backup verify <SNAP | --all> [--dest DIR]
puffertel backup prune [--keep N] [--dry-run] [--dest DIR]
puffertel restore <SNAP> [--dry-run] [--dest DIR]
```

For coding agents, install or reference [skills/puffertel/SKILL.md](skills/puffertel/SKILL.md) — it encodes the full workflow for deriving configs, setting up ViewSpec IR dashboards, logging Experiment DAG branches, attaching autopsy reports, and managing backups.

---

## Verification & Reliability

Observatory is built so data corruption, silent log truncation, and offset drift are caught at both the mathematical spec level and the compiled binary level:

- **Formal State-Machine Proofs (Bend 2 + Lean 4.34.0 kernel):** `LAWS.bend` and `PROOF.bend` contain **119 constructive proofs** across six specification modules (`puf1.bend`, `mipmap.bend`, `security.bend`, `journal.bend`, `backup.bend`, `sync.bend`), independently re-checked by the proven Lean 4.34.0 BendTT kernel via `--verdict`.
- **TigerBeetle-Style Deterministic Simulation & Model Checking (`blood_hub/verify_tests.blood`):** Uses Blood's `pkg/verify` and `std.sim.SimHost` / `SimFsFaults` to run the real production storage, compaction, deletion, backup/restore, and SSH puller code inside a deterministic simulated OS:
  - **Exhaustive model checking & conformance (`Spec.explore` + `Spec.conform`):** Walks every reachable state of the Journal/Backup/Restore and SSH Sync state machines and asserts the real Blood implementation matches every edge.
  - **Seeded chaos DST (`SimFsFaults` + `Env.disk_crash()`):** Injects `EIO`, `ENOSPC`, `subsector_tear`, dirty-page loss on failed `fsync`, and hard power cuts across deterministic seeds and verifies 100% survival of committed BLAKE3 store digests.
  - **Property fuzzing & mutation gates (`verify.property` + `verify.breaks`):** Fuzzes `PUF1`, `PTJ2` single-bit flips (asserting 100% CRC32C detection), `PFS1` `[x, min, max, mean]` bounds, and path/auth validators, with mutation tests confirming deliberate safety regressions fail immediately.

```bash
# Formal proofs (Bend 2 + Lean 4.34.0 kernel)
bend LAWS.bend --verdict
bend PROOF.bend --verdict

# Pure-Blood unit tests, exhaustive model checks, conformance, fuzzers & 100-seed DST chaos
cd blood_hub
blood check
blood test --engine native
blood test verify_tests.blood -k "DST seeded chaos" --seeds 0:100 --engine native

# Observatory UI unit tests + WebAssembly build check
cd ../rune_ui
cargo test --locked
cargo check --target wasm32-unknown-unknown --locked
```

---

## Repository Layout

- `blood_hub/` — **100% pure Blood** single binary (`puffertel`): `PUF1` ingest, `PTJ2`/`PTZ2` CRC32C storage, BLAKE3 backup/restore, HTTP + Unix server, SSH pullers, and all CLI commands
  - `blood_hub/verify_tests.blood` — TigerBeetle-style DST chaos simulator, `pkg/verify` exhaustive model checks, real SUT conformance, property fuzzers, and mutation gate
- `rune_ui/` — native GPU + WebAssembly **Observatory** UI (`anomalyco/rune`)
- `*.bend` (`puf1.bend`, `mipmap.bend`, `security.bend`, `journal.bend`, `backup.bend`, `sync.bend`, `LAWS.bend`, `PROOF.bend`) — Lean-verified Bend 2 formal protocol & state-machine specifications
- `docs/screenshots/` — live Observatory screenshots embedded in this README
- `ui/` — zero-build HTML/Canvas fallback web client
- `tunnel/` — optional Cloudflare Named Tunnel config example
- `skills/puffertel/SKILL.md` — coding-agent skill for operating Observatory via `puffertel`
