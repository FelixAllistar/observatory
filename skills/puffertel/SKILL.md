---
name: puffertel
description: Manage the local PufferTel Blood telemetry hub, remote SSH boxes (Vast/cloud), runs, ViewSpec IR dashboards, Experiment DAGs, and Observatory UI. Use whenever starting/checking telemetry, adding or removing a remote training box, querying metrics, deriving configs, launching runs, attaching autopsy reports, or exporting experiments.
---

# PufferTel CLI (`puffertel`)

`puffertel` (installed at `~/.local/bin/puffertel`, a **100% pure-Blood** single native binary — zero bash, zero Python) manages the local telemetry hub (`http://127.0.0.1:8420`, Zstd-compressed `PTZ1` journal + live append log), multiplexed OpenSSH `ControlMaster` `.puf` pullers for remote boxes, and the native Windows/Linux **Observatory** UI.

## Core Rules
- **Never spawn `--agent` manually.** `puffertel add-box` and `puffertel start` automatically spawn and detach (`setsid`) one background puller per box in `~/.config/puffertel/boxes.conf`.
- **Training runs only need `telemetry = auto`** (or `PUFFER_TELEMETRY=/path/to/logs/puf`) in the remote repo — no agent or cloudflared is needed on the remote box.
- **Smoke tests:** Always pass `--base.telemetry=''` for short local smoke tests (`<1M` steps / sanity checks) so they don't pollute Observatory's run list.
- **NEVER hand-decode `PFS1`/`PFS2` binary series in ad-hoc scripts.** Always use `puffertel query` to inspect metrics, compare curves, or pull JSON — it enforces the canonical `[x, min, max, mean]` column mapping, asserts `min <= mean <= max` on every bucket, and emits explicitly labeled fields (`mean`, `min`, `max`).
- **NEVER hand-write experiment `.ini` configs from scratch.** Always derive new configs from a parent Observatory run or parent `.ini` using `puffertel config derive <parent_run_or_ini> <out.ini> --run-id <ID> --set section.key=val ...`, and verify the printed diff table (or run `puffertel config diff <parent> <child>`) before launching so zero keys can silently drop or drift (e.g., `reward_clip`, `reset_pool_size`, `vf_coef`, shaping rewards).
- **ALWAYS configure ViewSpec IR (`puffertel view set` / `puffertel view baseline`) whenever launching a new run or adding new live telemetry.** Observatory hot-reloads `~/.config/puffertel/views/{runs/<run_id>.json, envs/<env>.json, global.json}` live with zero recompile or restart (`schemaVersion: 2`). Every new experiment should get a `run:<run_id>` (and updated `env:<env>` when new env metrics are added) ViewSpec containing:
  - A `note` banner inside `pages.inspect` with the hypothesis and exact step-gate thresholds.
  - One or two compact stacked clickable `kpi_strip` / `metric_group` rows (up to 10 tiles each) surfacing every metric the user should watch (clicking any tile plots it on the Hero Chart).
  - Curated 6-panel `grid_metrics` for the Curves 2×3 tab.
  - A `"baseline": "<run_id_or_hash_prefix>"` field (or `puffertel view baseline`) to hot-reload the dashed amber Ghost Baseline overlay on every chart.
  - Live `"alerts"` (`id`, `label`, `metric`, `op`, `threshold`, `severity`, `only_active`) for SPS drops, entropy collapse, value spikes, or env-specific failure walls.
  *(Note: Metric Wall `★` star pins live in `~/.config/puffertel/ui.json`; `note`, `kpi_strip`, `grid_metrics`, `baseline`, and `alerts` all hot-reload live from ViewSpec JSON.)*
- **Attach structured autopsy/eval reports (`puffertel report attach`)** after evals: Observatory's **Eval & Autopsy** tab natively renders both structured **JSON** (`{"title", "summary": {...}, "bars": [{"label", "pct", "detail"}], "sections": [{"heading", "body"}]}`) and structured **Markdown/text** (`=== SECTION ===`, `--- Sub ---`, `Label : 73.6% (n/N)`) as KPI cards, horizontal percentage bars, and word-wrapped sections.
- **Restarting a run with the same `run_id` is handled automatically:** the puller detects file truncation or mid-frame mismatch and resets its byte offset to `0`.

## Commands

```bash
# Check hub + every configured box's puller status
puffertel status
puffertel boxes

# Start / stop / tail logs
puffertel start
puffertel stop
puffertel logs

# Add a remote SSH box (automatically starts its detached ControlMaster puller)
puffertel add-box <NAME> <USER@HOST> <SSH_PORT> <REMOTE_PUF_DIR> [SSH_KEY_PATH]
# Example (Vast.ai):
puffertel add-box craftax_4090 root@71.221.8.74 59931 /workspace/craftax_v4/logs/puf ~/.ssh/vast_ed25519

# Remove a box (stops its puller and removes from boxes.conf; un-ended runs from removed boxes auto-stop)
puffertel remove-box <NAME>

# Delete runs safely across both live frames.log and Zstd frames.log.zst (with .bak backups) or clear demo runs
puffertel delete-run <run_hash_or_run_id_substr>
puffertel clear-demo

# Launch Observatory (Windows .exe on WSL2) or rebuild Windows .exe after UI edits
puffertel rune
puffertel build-win

# Hierarchical ViewSpec IR dashboards (hot-reloaded live by Observatory with zero restart)
puffertel view init                                                  # write default global/craftax/nethack specs
puffertel view list                                                  # list installed specs
puffertel view set global|env:<NAME>|run:<ID> <file.json>            # override dashboard layout at any level
puffertel view baseline global|env:<NAME>|run:<ID> <run_or_hash|none> # live hot-reload Ghost Baseline overlay

# Experiment DAG (Define -> Branch -> Update -> Inspect)
puffertel exp add <ID> --env <ENV> [--title "..."] [--parent <PARENT>] [--run <RUN_ID>] [--budget "20B"] [--metric env/score] [--set k=v ...] [--hypothesis "..."] [--status planned|active|done|abandoned]
puffertel exp branch <ID> --from <PARENT> [--title "..."] [--run <RUN_ID>] [--set k=v ...] [--hypothesis "..."]
puffertel exp update <ID> [--status planned|active|done|abandoned] [--run <RUN_ID>] [--result "..."] [--note "..."] [--set k=v ...]
puffertel exp show <ID>
puffertel exp delete <ID>
puffertel exp list [--env <ENV>]
puffertel exp tree [--env <ENV>]

# Extensible Autopsy / Eval Report hook (rendered in Observatory's Eval & Autopsy tab)
puffertel report attach <run_id_or_hash> <report.json|md>
puffertel report show <run_id_or_hash>

# Safe, labeled metric & curve queries (ALWAYS use instead of raw /api/series decoding!)
puffertel query runs [--env craftax] [--json]
puffertel query metrics <run_id_or_hash>
puffertel query env/score <run1> [run2 ...] [--x steps|uptime|epoch] [--at 1B,2B,4B] [--json]
puffertel query verify                                               # assert min<=mean<=max across every run

# Deterministic Config Derivation & Diffing (NEVER hand-write .ini files from scratch!)
puffertel config show <run_or_ini> [--section train] [--json]
puffertel config diff <parent_run_or_ini> <child_run_or_ini>
puffertel config derive <parent_run_or_ini> <out.ini> --run-id <ID> --set train.lr=5e-5 --set ...

# Journal Compression (Blood native Zstd PTZ2), Cryptographic Backups, Remote Box Launch, & Reproducible Publish Export
puffertel compact                                                    # verified pre-compact backup + lossless PTZ2 Zstd compaction
puffertel backup create [--dest DIR] [--reason TAG]                  # BLAKE3-verified immutable snapshot + full replay verification
puffertel backup list [--dest DIR]                                   # list completed backup snapshots
puffertel backup verify <SNAP | --all> [--dest DIR]                  # verify BLAKE3 digests, replay, and min<=mean<=max across all runs
puffertel backup prune [--keep N] [--dry-run] [--dest DIR]           # prune old snapshots (never removes last verified snapshot)
puffertel restore <SNAP> [--dry-run] [--dest DIR]                    # verify snapshot -> pre-restore safety backup -> staged atomic restore
puffertel launch <box> --cmd "<train cmd>" [--config out.ini] [--remote-config /path.ini] [--workdir /dir] [--name tag]
puffertel export [--env craftax] [--out ./bundle_dir]                # export Mermaid DAG + CSV + reports publish bundle
```

## Quick Verification
```bash
puffertel status
puffertel query runs --env craftax
```
