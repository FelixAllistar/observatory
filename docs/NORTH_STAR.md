# Observatory & PufferTel — North Star

> **Define → Run → Observe → Document → Publish**

Observatory + PufferTel is an end-to-end, agent-first research harness for RL and scientific computing: from hypothesis to experiment execution, live observation, verified documentation, and reproducible publication — designed so it is impossible to silently lose data, forget to record a config diff, or misreport a result.

---

## Core Architecture Principle: Clean Split Between Agent & Human

Just like Baku is a CLI harness for Blender that coding agents drive while humans inspect renders:
- **Coding agents drive the CLI (`puffertel`)** — defining experiments, branching runs, editing configs, launching training/evals on local or remote boxes, attaching autopsy/eval reports, and logging conclusions from any machine (local terminal, SSH, remote box, phone/cloud agent).
- **Humans drive Observatory** — fast, native GPU UI (Windows/Linux/macOS + WASM) for live vitals, curves, multi-dimensional sweeps (Constellation), eval playback/autopsies, config diffs, and experiment DAG review.
- **No chat box inside Observatory; no giant telemetry dumps inside the coding agent.** Both talk cleanly through the same durable hub & CLI contract.

---

## The Five Stages

1. **Define**
   - Per-environment **Experiment DAG** (flowchart of hypotheses, parent/child branches, config diffs, and status) managed via `puffertel exp ...` CLI commands and visualized in Observatory.
   - Config editing & diffing as first-class citizens so every experiment branch records exact parameter deltas from its parent.
2. **Run**
   - Box & training management through `puffertel` (edit config, launch/stop/resume training runs on local or remote boxes without hand-managing terminals or port forwarding).
   - Zero-overhead `PUF1` binary streaming from training processes (`telemetry = auto`) with crash-safe durability.
3. **Observe**
   - Glanceable PufferLib-style vitals header + interactive hero curves + synchronized live metric sparkline wall.
   - Sweeps & individual runs unified in **Constellation** (including future 3D rotatable multi-axis scatter).
   - Cross-platform persistent UI preferences (hidden runs, pinned/hidden metrics, EMA, layout) locally now and synced to the server later.
4. **Document**
   - Automatic, durable capture of full configs, config diffs, checkpoints, and end-of-run reports — zero manual copy-paste.
   - **Extensible per-environment Eval & Autopsy hook** (`PUF1` + `puffertel` CLI): supports both visual frame streams (RGB / ASCII / tiles) and structured text/JSON autopsy reports (e.g. Craftax floor reach, achievements, death causes) without hardcoding environment-specific logic into the hub.
5. **Publish**
   - Verified, reproducible experiment DAGs, curves, diffs, and reports ready for sharing or publication.
   - **Bend 2 formal invariants** guarding protocol validation, durability, and numeric integrity without spamming checks or hurting hot-path performance — no silent failures, no corrupted research data.

---

## Roadmap Priorities (In Order)
1. **UI polish & ergonomics** (current): persistent UI state, right-click menus, animated live indicators, glanceable PufferLib vitals strip, real-time EMA sync across hero & tiles, clear metric hover tooltips.
2. **Experiment DAG & CLI (`puffertel exp`)**: add/update/branch/annotate experiments per env, linked directly to `run_hash`es and config diffs.
3. **Extensible Eval / Autopsy hook**: sleek `SKILL_ISSUES.md`-clean hook for structured text/JSON eval reports + visual frames on a per-env basis.
4. **Box training launcher & config editor**: edit configs and launch/manage training runs on configured boxes from CLI + Observatory.
5. **Log compaction & multi-user server sync**: compacting large `frames.log` journals, backup/sync, and team-hosted Observatory.
