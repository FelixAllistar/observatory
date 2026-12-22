# Observatory · PufferTel

Run `../puffertel rune` from WSL2. The launcher checks the hub before starting
one and builds the release binary. To connect directly, run
`PUF_HUB=http://127.0.0.1:8420 target/release/puffertel-rune`.
Native HTTP is intended for loopback or a local tunnel. Run Cargo commands
from this directory so rustup selects Rune's 1.99.1 toolchain. Cargo 1.95
rejects the pinned workspace's `rune-codecs` feature inheritance.

- Overview opens first. The wall follows the focused run. The delta compares
  the latest two bucket means. Click a cell to plot that metric. Overview
  requests up to 128 runs at 256 buckets, sampling across sweeps and reserving
  a slot for the focused tile. Other tiles use 48 buckets each. Use Curves
  to plot the entire selection at 512 buckets. Pin and Hide act on the focused metric for this session.
- Click colored dots to compare runs. Click a row or star to focus one run for
  evaluation and checkpoints. Downloads use the current directory and never
  overwrite an existing file.
- Sweeps use `cfg.sweep`, `sweep_id` or `sweep_name`, falling back to the
  environment. Curves interpolate within each run's sampled range. The median
  and quartiles use smoothed means and the outer envelope includes bucket
  extrema. EMA is the weight of the previous smoothed value.
- Constellation minimizes X and maximizes Y. The default axes show uptime and
  environment score. Color identifies the environment and point size reflects
  policy hidden size when available.
  Numeric config keys appear with their full paths in the menu.
- Live Eval launches the selected checkpoint with `--headless`. The executable
  path is on the hub host and must be allowed by the hub's `--eval-allow`
  option. The binary path is retained while the app is open.
- Config differences compare all selected runs across pages.

## Headless verification

With a populated hub, choose tabs 0 through 4 in navigation order.

```sh
cargo build --release --locked
cargo test --locked
PUF_TAB=1 PUF_HUB=http://127.0.0.1:18456 target/release/puffertel-rune \
  --size 1280x800 --scale 1 --settle --snap screenshots/curves.png --tree target/curves.json
```

The checked-in screenshots use synthetic telemetry sent through the Bend hub.
For the eight-run demo, set `PUF_SOCKET` and `PUF_CKPT_DIR` to the isolated
hub's socket and checkpoint directory and run `PUF_DEMO_SECS=-1 python3 ../demo.py`.
The sample files exercise downloads and are synthetic. Use a trained checkpoint
and enter its compatible executable path to launch a real evaluation.

### Sidebar and load benchmark

With an isolated hub on port 18457, set `PUF_SOCKET` and `PUF_CKPT_DIR` to its
socket and checkpoint directory. Run `python3 ../demo.py --runs 500 --points 20 --once`
and wait for all 10,000 ticks and end frames to arrive. The benchmark covers
full loads and unchanged polls separately. It times construction and disposal
of the element tree, excluding layout and painting.

```sh
export PUF_HUB=127.0.0.1:18457
cargo test --release --locked stress_500 -- --ignored --nocapture
PUF_TAB=0 target/release/puffertel-rune --size 1280x800 --scale 1 --fps 120 \
  --script tests/sidebar.json --settle --tree target/sidebar.json
python3 - <<'PY'
import json
rows = {e["key"]: e for e in json.load(open("target/sidebar.json"))["elements"]
        if e.get("key", "").startswith("run-")}
assert len(rows) <= 25
assert rows["run-212"]["rect"][1] == 266
assert rows["run-212"]["fill"] == "#151b26ff"
PY
```

## Browser

```sh
cargo check --target wasm32-unknown-unknown --locked
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo build --release --target wasm32-unknown-unknown --locked
wasm-bindgen --target web --out-dir dist --out-name app \
  target/wasm32-unknown-unknown/release/puffertel-rune.wasm
echo '<!doctype html><meta charset=utf-8><title>Observatory</title><script type=module>import init from "./app.js"; await init()</script>' > dist/index.html
```

Serve the whole directory, including snippets, on the same origin as
`/api/`. The browser uses fetch and the native client uses TCP.
