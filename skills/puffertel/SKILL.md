---
name: puffertel
description: Manage the local Observatory (`puffertel`) pure-Blood telemetry hub, remote SSH boxes (Vast/cloud), runs, ViewSpec IR dashboards, Experiment DAGs, cryptographic backups/restores, and Observatory GPU UI. Use whenever starting/checking telemetry, adding or removing a remote training box, querying metrics, deriving configs, launching runs, attaching autopsy reports, backing up/restoring data, or exporting experiments.
---

# Observatory CLI (`puffertel`)

`puffertel` (installed at `~/.local/bin/puffertel`, a **100% pure-Blood** single native binary — zero bash, zero Python) manages the local telemetry hub (`http://127.0.0.1:8420`, CRC32C-checksummed `PTJ2` live journal + `PTZ2` Zstd archive, backwards-compatible with legacy `frames.log` / `PTZ1`), generation-aware OpenSSH `ControlMaster` `.puf` pullers for remote boxes, BLAKE3-verified immutable backups, and the native GPU **Observatory** UI.

## Core Rules
- **Never spawn `--agent` manually.** `puffertel add-box` and `puffertel start` automatically spawn and detach (`setsid`) one exclusively-locked background puller per box in `~/.config/puffertel/boxes.conf`.
- **Training runs only need `telemetry = auto`** (or `PUFFER_TELEMETRY=/path/to/logs/puf`) in the remote repo — no agent, daemon, or `cloudflared` is needed on the remote box.
- **Smoke tests:** Always pass `--base.telemetry=''` for short local smoke tests (`<1M` steps / sanity checks) so they don't pollute Observatory's run list.
- **NEVER manually edit, truncate, or `rm` journal files (`frames.log*`).** Always use `puffertel compact`, `puffertel delete-run`, `puffertel backup`, and `puffertel restore`. Every destructive maintenance command acquires the exclusive store lock (`$data_dir/.puffertel.lock`), takes and verifies a BLAKE3 pre-mutation safety backup first, and swaps copy-on-write only after full replay verification.
- **NEVER hand-decode `PFS1`/`PFS2` binary series in ad-hoc scripts.** Always use `puffertel query` to inspect metrics, compare curves, or pull JSON — it enforces the canonical `[x, min, max, mean]` column mapping, asserts `min <= mean <= max` on every bucket, and emits explicitly labeled fields (`mean`, `min`, `max`).
- **NEVER hand-write experiment `.ini` configs from scratch.** Always derive new configs from a parent Observatory run or parent `.ini` using `puffertel config derive <parent_run_or_ini> <out.ini> --run-id <ID> --set section.key=val ...`, and verify the printed diff table (or run `puffertel config diff <parent> <child>`) before launching so zero keys can silently drop or drift (e.g., `reward_clip`, `reset_pool_size`, `vf_coef`, shaping rewards).
- **ALWAYS configure ViewSpec IR (`puffertel view set` / `puffertel view baseline`) whenever launching a new run or adding new live telemetry.** Observatory hot-reloads `~/.config/puffertel/views/{runs/<run_id>.json, envs/<env>.json, global.json}` live with zero recompile or restart (`schemaVersion: 2`). Every new experiment should get a `run:<run_id>` (and updated `env:<env>` when new env metrics are added) ViewSpec containing:
  - A `note` banner inside `pages.inspect` with the hypothesis and exact step-gate thresholds.
  - One or two compact stacked clickable `kpi_strip` / `metric_group` rows (up to 10 tiles each) surfacing every metric the user should watch (clicking any tile plots it on the Hero Chart).
  - Curated 6-panel `grid_metrics` for the Curves 2×3 tab.
  - A `"baseline": "<run_id_or_hash_prefix>"` field (or `puffertel view baseline`) to hot-reload the dashed amber Ghost Baseline overlay on every chart.
  - Live `"alerts"` (`id`, `label`, `metric`, `op`, `threshold`, `severity`, `only_active`) for SPS drops, entropy collapse, value spikes, or env-specific failure walls.
  *(Note: Metric Wall `★` star pins live in `~/.config/puffertel/ui.json`; `note`, `kpi_strip`, `grid_metrics`, `baseline`, and `alerts` all hot-reload live from ViewSpec JSON. Corrupt existing ViewSpec/experiment JSON is rejected rather than silently overwritten.)*
- **Attach structured autopsy/eval reports (`puffertel report attach`)** after evals: Observatory's **Eval & Autopsy** tab natively renders both structured **JSON** (`{"title", "summary": {...}, "bars": [{"label", "pct", "detail"}], "sections": [{"heading", "body"}]}`) and structured **Markdown/text** (`=== SECTION ===`, `--- Sub ---`, `Label : 73.6% (n/N)`) as KPI cards, horizontal percentage bars, and word-wrapped sections.
- **Run restarts & large eval frames are handled automatically:** the puller tracks `(offset, start_frame_BLAKE3)` per remote `.puf` file, assembles >1 MiB eval frames across bounded reads without false resets, and only resets to offset `0` on verified file shrink or start-frame digest change.
- **Safe deletion & experiment updates:** `puffertel delete-run` filters frame-by-frame by exact run identity (never wiping sibling runs sharing a source) and rejects ambiguous substrings. `puffertel exp add` / `branch` refuse to overwrite an existing experiment ID unless `--force` is explicitly passed.

## Commands

```bash
# Hub & remote box lifecycle
puffertel start                                                      # start hub (127.0.0.1:8420) + all box pullers
puffertel stop                                                       # stop all pullers + hub cleanly
puffertel status                                                     # hub + live puller status per box
puffertel boxes                                                      # list configured SSH boxes
puffertel logs                                                       # tail live server/puller logs
puffertel token                                                      # print admin token and read-only login URL
puffertel share                                                      # restart with --require-auth + Cloudflare Quick Tunnel

# Add / remove remote SSH boxes (ControlMaster puller auto-managed)
puffertel add-box <NAME> <USER@HOST> <SSH_PORT> <REMOTE_PUF_DIR> [SSH_KEY_PATH]
# Example (Vast.ai):
puffertel add-box craftax_4090 root@71.221.8.74 59931 /workspace/craftax_v4/logs/puf ~/.ssh/vast_ed25519
puffertel remove-box <NAME>

# Launch Observatory UI (native Windows Observatory.exe on WSL2; pass --wsl for Linux build)
puffertel rune [--wsl]
puffertel build-win                                                  # rebuild native Windows Observatory.exe

# Journal maintenance & cryptographic backups (all take verified pre-mutation safety backups)
puffertel compact                                                    # pre-compact backup + lossless PTZ2 Zstd compaction
puffertel delete-run <exact_hash_prefix_or_unique_id_substr>         # frame-level run-identity delete + pre-delete backup
puffertel clear-demo                                                 # remove synthetic demo runs safely
puffertel demo [--runs N] [--steps N]                                # stream synthetic demo runs to local Unix socket
puffertel backup create [--dest DIR] [--reason TAG]                  # BLAKE3-verified immutable snapshot + full replay check
puffertel backup list [--dest DIR]                                   # list completed snapshots
puffertel backup verify <SNAP | --all> [--dest DIR]                  # verify BLAKE3 digests, replay & min<=mean<=max
puffertel backup prune [--keep N] [--dry-run] [--dest DIR]           # prune old snapshots (never removes last verified)
puffertel restore <SNAP> [--dry-run] [--dest DIR]                    # verify -> pre-restore backup -> staged atomic restore

# Hierarchical ViewSpec IR dashboards (hot-reloaded live by Observatory with zero restart)
puffertel view init                                                  # write default global/craftax/nethack specs
puffertel view list                                                  # list installed specs
puffertel view set global|env:<NAME>|run:<ID> <file.json>            # override dashboard layout at any level
puffertel view baseline global|env:<NAME>|run:<ID> <run_or_hash|none> # live hot-reload Ghost Baseline overlay

# Experiment DAG (Define -> Branch -> Update -> Inspect)
puffertel exp add <ID> --env <ENV> [--title "..."] [--parent <PARENT>] [--run <RUN_ID>] [--budget "20B"] [--metric env/score] [--set k=v ...] [--tag TAG ...] [--hypothesis "..."] [--status planned|active|done|abandoned] [--force]
puffertel exp branch <ID> --from <PARENT> [--title "..."] [--run <RUN_ID>] [--budget "20B"] [--metric env/score] [--set k=v ...] [--tag TAG ...] [--hypothesis "..."] [--status planned|active|done|abandoned] [--force]
puffertel exp update <ID> [--title "..."] [--status planned|active|done|abandoned] [--run <RUN_ID>] [--budget "..."] [--metric ...] [--hypothesis "..."] [--result "..."] [--note "..."] [--set k=v ...]
puffertel exp show <ID>
puffertel exp delete <ID>
puffertel exp list [--env <ENV>]
puffertel exp tree [--env <ENV>]

# Extensible Autopsy / Eval Report hook (rendered in Observatory's Eval & Autopsy tab)
puffertel report attach <run_id_or_hash> <report.json|md>
puffertel report show <run_id_or_hash>

# Safe, labeled metric & curve queries (ALWAYS use instead of raw /api/series decoding!)
puffertel query runs [--env craftax] [--json]
puffertel query metrics <run_id_or_hash> [--json]
puffertel query env/score <run1> [run2 ...] [--x steps|uptime|epoch] [--buckets 120] [--at 1B,2B,4B] [--all] [--json]
puffertel query verify                                               # assert min<=mean<=max across every run

# Deterministic Config Derivation & Diffing (NEVER hand-write .ini files from scratch!)
puffertel config show <run_or_ini> [--section train] [--json]
puffertel config diff <parent_run_or_ini> <child_run_or_ini> [--include-sweep]
puffertel config derive <parent_run_or_ini> <out.ini> --run-id <ID> [--default-ini base.ini] [--keep-sweep] [--allow-new] --set train.lr=5e-5 --set ...

# Remote Box Launch & Reproducible Publish Export
puffertel launch <box> --cmd "<train cmd>" [--config out.ini] [--remote-config /path.ini] [--workdir /dir] [--name tag]
puffertel export [--env craftax] [--out ./bundle_dir]                # export Mermaid DAG + CSV + reports publish bundle
```

## Quick Verification
```bash
puffertel status
puffertel query runs --env craftax
puffertel backup verify --all
```
