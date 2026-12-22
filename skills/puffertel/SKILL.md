---
name: puffertel
description: Manage the local PufferTel Bend 2 telemetry hub, remote SSH boxes (Vast/cloud), runs, and Observatory UI. Use whenever starting/checking telemetry, adding or removing a remote training box, or cleaning up runs.
---

# PufferTel CLI (`puffertel`)

`puffertel` (installed at `~/.local/bin/puffertel`) manages the local Bend 2 telemetry hub (`http://127.0.0.1:8420`), automatic SSH `.puf` pullers for remote boxes, and the native Windows/Linux **Observatory** UI.

## Core Rules
- **Never spawn `--agent` manually.** `puffertel add-box` and `puffertel start` automatically spawn and detach (`setsid`) one background puller per box in `~/.config/puffertel/boxes.conf`.
- **Training runs only need `telemetry = auto`** (or `PUFFER_TELEMETRY=/path/to/logs/puf`) in the remote repo — no agent or cloudflared is needed on the remote box.
- **Smoke tests:** Always pass `--base.telemetry=''` for short local smoke tests (`<1M` steps / sanity checks) so they don't pollute Observatory's run list.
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

# Add a remote SSH box (automatically starts its detached puller)
puffertel add-box <NAME> <USER@HOST> <SSH_PORT> <REMOTE_PUF_DIR> [SSH_KEY_PATH]
# Example (Vast.ai):
puffertel add-box craftax_4090 root@71.221.8.74 59931 /workspace/craftax_v4/logs/puf ~/.ssh/vast_ed25519

# Remove a box (stops its puller and removes from boxes.conf)
puffertel remove-box <NAME>

# Delete runs from the durable journal (frames.log)
puffertel delete-run <run_hash_or_run_id_substr>
puffertel clear-demo

# Launch Observatory (Windows .exe on WSL2) or rebuild Windows .exe after UI edits
puffertel rune
puffertel build-win

# Hierarchical ViewSpec IR dashboards (hot-reloaded by Observatory with zero recompile)
puffertel view init                                       # write default global/craftax/nethack specs
puffertel view list                                       # list installed specs
puffertel view set global|env:<NAME>|run:<ID> <file.json> # override dashboard layout at any level

# Experiment DAG (Define -> Branch -> Update -> Inspect)
puffertel exp add <ID> --env <ENV> [--parent <PARENT>] [--run <RUN_ID>] [--hypothesis "..."]
puffertel exp update <ID> [--status active|done|abandoned] [--run <RUN_ID>] [--result "..."] [--note "..."]
puffertel exp list [--env <ENV>]
puffertel exp tree [--env <ENV>]

# Extensible Autopsy / Eval Report hook (rendered in Observatory's Live Eval tab)
puffertel report attach <run_id_or_hash> <report.json|md>
puffertel report show <run_id_or_hash>
```

## Quick Verification
```bash
puffertel status
curl -s http://127.0.0.1:8420/api/runs | python3 -c "import sys,json; [print(r['run_hash'][:8], r['run_id'], r['box'], r['status'], r['latest_steps']) for r in json.load(sys.stdin)['runs']]"
```
