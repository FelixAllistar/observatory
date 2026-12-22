#!/usr/bin/env python3
"""Seed realistic live demo runs, checkpoints, and animated ANSI eval frames into Observatory."""
import argparse
import math
import os
import random
import socket
import struct
import time

SOCK = os.environ.get("PUF_SOCKET", "/tmp/puffer_tel.sock")
CKPT_DIR = os.environ.get("PUF_CKPT_DIR", "checkpoints")
LIVE_SECS = float(os.environ.get("PUF_DEMO_SECS", "0"))  # 0 = run until Ctrl+C

METRICS = [
    b"env/score", b"env/episode_return", b"env/episode_length", b"env/max_depth",
    b"SPS", b"loss/policy", b"loss/value", b"loss/entropy",
    b"perf/rollout", b"perf/train", b"rnd/error", b"pool/size",
]

HERO_RUNS = [
    ("craftax_v9_01", "craftax", "china1", 1, .0003, 512, 8192, 30_000_000, 3230, 2677),
    ("craftax_v9_02", "craftax", "china1", 2, .0005, 448, 4096, 30_000_000, 2840, 2410),
    ("nethack_valk_01", "nethack", "us-west", 3, .0010, 384, 8192, 24_500_000, 5870, 1892),
    ("nethack_valk_02", "nethack", "us-west", 4, .0015, 256, 4096, 24_500_000, 8240, 1740),
    ("breakout_01", "breakout", "local", 5, .0004, 256, 8192, 18_000_000, 1470, 412),
    ("breakout_02", "breakout", "local", 6, .0008, 128, 4096, 18_000_000, 920, 398),
    ("cartpole_01", "cartpole", "local", 7, .0020, 128, 4096, 2_000_000, 1810, 500),
    ("osrs_01", "osrs", "china1", 8, .0012, 320, 8192, 12_400_000, 2240, 1120),
]

ENV_SPECS = [
    ("craftax", 30_000_000, 3600, 2750),
    ("nethack", 25_000_000, 6400, 2100),
    ("breakout", 18_000_000, 1500, 450),
    ("cartpole", 3_000_000, 900, 500),
    ("osrs", 14_000_000, 2600, 1250),
]
BOXES = ["china1", "us-west", "eu-north", "local"]
HIDDENS = [128, 256, 320, 384, 448, 512, 768]
BATCHES = [2048, 4096, 8192, 16384]


def parse_count(raw):
    s = raw.strip().lower()
    if s.endswith("k"):
        return int(float(s[:-1]) * 1000)
    if s.endswith("m"):
        return int(float(s[:-1]) * 1_000_000)
    return int(s)


def make_runs(n_runs):
    runs = list(HERO_RUNS[:n_runs])
    rng = random.Random(42)
    for idx in range(len(runs), n_runs):
        seed = idx + 1
        env, base_steps, base_dur, base_score = ENV_SPECS[idx % len(ENV_SPECS)]
        box = BOXES[idx % len(BOXES)]
        sweep = 1 + (idx // len(ENV_SPECS)) % 4
        rid = f"{env}_s{sweep}_{seed:03d}"
        lr = round(10 ** rng.uniform(-3.8, -2.5), 5)
        hidden = rng.choice(HIDDENS)
        mb = rng.choice(BATCHES)
        dur = max(300, int(base_dur * rng.uniform(0.35, 1.45)))
        steps = max(1_000_000, int(base_steps * rng.uniform(0.3, 1.15)))
        # Realistic Pareto correlation: higher hidden/duration trends higher with noise
        cap_bonus = 0.55 + 0.45 * (hidden / 768.0) + 0.25 * (dur / base_dur)
        target = max(40.0, round(base_score * cap_bonus * rng.uniform(0.55, 1.05), 1))
        runs.append((rid, env, box, seed, lr, hidden, mb, steps, dur, target))
    return runs


def pack_frame(ftype, aux, payload, seq, flags=0):
    return struct.pack("<4sBBHII", b"PUF1", ftype, flags, aux, len(payload), seq) + payload


def arena(ep, step, score):
    cells = bytearray(80 * 24 * 4)

    def put(x, y, char, color):
        offset = 4 * (80 * y + x)
        cells[offset:offset + 4] = bytes((ord(char), color, 1, 0))

    rng = random.Random(17)
    for y in range(24):
        river = int(53 + 7 * math.sin(y / 4))
        for x in range(80):
            if abs(x - river) < 5:
                put(x, y, "~", 4 if rng.random() < .8 else 6)
            elif rng.random() < .12:
                put(x, y, "^", 2)
            else:
                put(x, y, ".", 8)
    for y in range(8, 16):
        for x in range(21, 39):
            if y in (8, 15) or x in (21, 38):
                put(x, y, "#", 7)
            else:
                put(x, y, ".", 8)
    put(38, 12, "+", 3)
    put(25, 10, "*", 11)
    put(30 + step % 14, 12, "@", 15)
    meta = struct.pack("<QIHHBBHffI", ep, step, 80, 24, 3, 0, 0, 1.25, score, step % 8)
    return meta + cells


def tick(sock, run, i, total_pts, seq, rng):
    _, _, _, seed, _, hidden, _, total, duration, target = run
    t = i / total_pts
    rate = 2.7 + seed % 3 * .8
    progress = (1 - math.exp(-rate * t ** 1.25)) / (1 - math.exp(-rate))
    progress = .8 * progress + .2 * min(1, t)
    score = target * max(0, progress + rng.gauss(0, .012)) if i != total_pts else target
    values = [
        score, score * .85, 180 + 406 * progress + rng.gauss(0, 9), 1 + 13.6 * progress,
        42000 + 16000 / (1 + hidden / 512) + rng.gauss(0, 600),
        .42 * math.exp(-3 * t) + .01 + rng.gauss(0, .003),
        .82 * math.exp(-2.8 * t) + .08 + rng.gauss(0, .01),
        2.4 - 1.21 * progress + rng.gauss(0, .04),
        .22 + .04 * hidden / 512 + rng.gauss(0, .003),
        .34 + .08 * hidden / 512 + rng.gauss(0, .001),
        .6 * math.exp(-2.5 * t) + .06 + rng.gauss(0, .008), min(64, 3 + i // 2),
    ]
    payload = struct.pack("<QfI" + "f" * len(values), round(total * t), duration * t, i, *values)
    sock.send(pack_frame(3, len(values), payload, seq))
    if seed == 1 and i >= total_pts:
        sock.send(pack_frame(5, 0, arena(i // 80, i, score), seq + 1))
        return seq + 2
    return seq + 1


def main():
    ap = argparse.ArgumentParser(description="Seed stress-test demo runs into Observatory.")
    ap.add_argument("scale", nargs="?", default=None,
                    help="Optional total-ticks shorthand (e.g. 10k, 50k, 100k)")
    ap.add_argument("--runs", type=int, default=None, help="Number of runs (default: 50)")
    ap.add_argument("--points", type=int, default=None, help="Initial ticks per run (default: 200)")
    ap.add_argument("--live", type=int, default=8, help="Number of runs kept streaming live")
    ap.add_argument("--once", action="store_true", help="Seed initial points and exit")
    args = ap.parse_args()

    if args.scale:
        total_ticks = max(100, parse_count(args.scale))
        n_runs = args.runs or min(200, max(20, int(math.sqrt(total_ticks / 4))))
        n_points = args.points or max(20, total_ticks // n_runs)
    else:
        n_runs = args.runs or 50
        n_points = args.points or 200
    n_live = min(n_runs, max(0, args.live))

    runs = make_runs(n_runs)
    os.makedirs(os.path.join(CKPT_DIR, "demo"), exist_ok=True)
    shared_ckpt = os.path.join(CKPT_DIR, "demo", "demo_ckpt.bin")
    if not os.path.exists(shared_ckpt):
        with open(shared_ckpt, "wb") as f:
            f.write(b"PUF_DEMO_CKPT" * 512)
    shared_stat = os.stat(shared_ckpt)

    conns = []
    t_start = time.time()

    for run in runs:
        rid, env, box, seed, lr, hidden, mb, total, duration, target = run
        s = socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        s.connect(SOCK)
        rh = (0x5E7A000000000000 + seed) & 0xFFFFFFFFFFFFFFFF
        seq = 0
        env_b, rid_b, host_b = env.encode(), rid.encode(), box.encode()
        cfgs = [
            (b"train.learning_rate", f"{lr:.5f}".encode()),
            (b"policy.hidden_size", str(hidden).encode()),
            (b"train.minibatch_size", str(mb).encode()),
            (b"train.gamma", b"0.995"),
            (b"train.ent_coef", f"{0.005 * (1 + (seed % 3)):.4f}".encode()),
            (b"base.seed", str(100 + seed).encode()),
            (b"base.box", host_b),
        ]
        pl = struct.pack("<QQHHHH", rh, int((t_start - seed * 15) * 1e9),
                         len(env_b), len(rid_b), len(host_b), len(cfgs))
        pl += env_b + rid_b + host_b
        for k, v in cfgs:
            pl += struct.pack("<HH", len(k), len(v)) + k + v
        s.send(pack_frame(1, len(cfgs), pl, seq)); seq += 1

        spl = struct.pack("<HH", 0, len(METRICS))
        for m in METRICS:
            spl += struct.pack("<H", len(m)) + m
        s.send(pack_frame(2, len(METRICS), spl, seq)); seq += 1

        rng = random.Random(seed * 1337)
        for i in range(1, n_points + 1):
            seq = tick(s, run, i, n_points, seq, rng)

        if seed <= 8:
            for tag, frac in (("periodic", 0.5), ("best", 1.0)):
                rel = f"demo/{rid}_{tag}.bin"
                path = os.path.join(CKPT_DIR, rel)
                if not os.path.exists(path):
                    with open(path, "xb") as f:
                        f.write(b"PUF_DEMO_CKPT" * 512)
                st = os.stat(path)
                cpl = struct.pack("<QIHHQQ", int(total * frac), int(n_points * frac),
                                  len(rel), len(tag), st.st_size, st.st_mtime_ns) + rel.encode() + tag.encode()
                s.send(pack_frame(4, 0, cpl, seq)); seq += 1
        elif seed % 5 == 0:
            rel = "demo/demo_ckpt.bin"
            cpl = struct.pack("<QIHHQQ", total, n_points, len(rel), 4,
                              shared_stat.st_size, shared_stat.st_mtime_ns) + rel.encode() + b"best"
            s.send(pack_frame(4, 0, cpl, seq)); seq += 1

        if seed > n_live:
            exit_reason = 1 if (seed % 11 == 0) else (2 if (seed % 23 == 0) else 0)
            s.send(pack_frame(6, 0, struct.pack("<QfIIf", total, duration, n_points, exit_reason, target), seq))
            s.close()
        else:
            conns.append((s, run, seq, rng))

    dt = time.time() - t_start
    total_sent = n_runs * n_points
    print(f"Seeded {n_runs} runs x {n_points} pts = {total_sent:,} ticks "
          f"({n_live} live) into {SOCK} in {dt:.2f}s ({total_sent / max(dt, 1e-6):,.0f} ticks/s)",
          flush=True)

    if args.once or LIVE_SECS < 0:
        for s, *_ in conns:
            s.close()
        return

    i = n_points
    try:
        while LIVE_SECS == 0 or time.time() < t_start + LIVE_SECS:
            time.sleep(.6)
            i += 1
            conns = [(s, run, tick(s, run, i, n_points, seq, rng), rng) for s, run, seq, rng in conns]
    except KeyboardInterrupt:
        pass
    finally:
        for s, *_ in conns:
            s.close()


if __name__ == "__main__":
    main()
