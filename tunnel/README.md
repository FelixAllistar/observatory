# PufferTel Remote Access & Tunneling

`puffer_tel_server` binds to `127.0.0.1:8420` by default. Never expose it directly to `0.0.0.0` without an authenticated tunnel.

---

## 1. Quick Tunnel (`puffertel share`) — Zero Account / Ephemeral

Ideal for sharing a live training sweep link quickly from a workstation or cloud GPU box.

```bash
puffertel share
```

- Restarts the local Blood hub with `--require-auth --share` and starts `cloudflared tunnel --url http://127.0.0.1:8420`.
- Prints your 128-bit `read_token` and `admin_token`. Opening `https://<random>.trycloudflare.com/auth/login?token=<read_token>` sets an `HttpOnly; SameSite=Lax; Secure` cookie and strips `?token=` from the URL.
- **Keep `admin_token` local.** The quick tunnel URL is publicly reachable and rotates on every restart.
- Restores your normal local hub cleanly on `Ctrl+C`.

---

## 2. Named Cloudflare Tunnel + Access SSO — Stable Domain

Best for permanent team dashboards on your own domain with edge SSO:

```bash
cloudflared tunnel login
cloudflared tunnel create puffertel
cloudflared tunnel route dns puffertel tel.example.com
cp cloudflared-named.yml.example cloudflared-named.yml
# edit <TUNNEL-UUID>, credentials path, and hostname
cloudflared tunnel --config ./cloudflared-named.yml run puffertel
```

Enable **Cloudflare Access** on `tel.example.com` (email OTP / GitHub / Google SSO) so unauthenticated traffic is blocked at the edge before touching the server.

Keep `puffer_tel_server` running locally with `--host 127.0.0.1 --share`.

---

## 3. Tailscale Userspace (`tsnet`) — Rootless HPC / Vast.ai Boxes

Most container/Vast.ai/HPC environments lack `CAP_NET_ADMIN` or `/dev/net/tun`. Tailscale userspace networking works completely without root or kernel TUN:

```bash
# Run tailscaled in userspace mode with a SOCKS5/HTTP proxy or tailscale serve
tailscaled --tun=userspace-networking --socks5-server=localhost:1055 \
  --state="${HOME}/.local/share/tailscale/tailscaled.state" &

tailscale up --hostname=puffertel-box
tailscale serve --bg http://127.0.0.1:8420
```

- Private WireGuard P2P encryption (never exposed to the public internet).
- **Full line-rate HTTP Range pulls** for large checkpoint files without Cloudflare free-tier throttling.
- Alternatively, forward port `8420` over SSH: `ssh -L 8420:127.0.0.1:8420 user@gpu-box`.

---

## 4. Checkpoint Weights & Cloudflare R2 Backup

Quick tunnels and proxied HTTP CDNs are great for telemetry metadata (`PFS1` buckets, `RUN_INIT` configs, `80×24` NetHack eval frames), **not** multi-gigabyte weight archives.

Recommended setup:
- Configure `puffer_tel_server`'s optional async upload hook (`--r2-cmd`) to mirror checkpoints to **Cloudflare R2** (`$0` egress), S3, or NAS with content-hash dedup and retention (`latest` + `best-K` + every Nth).
- Use authenticated HTTP `Range` pulls (`/api/checkpoints/download?run=...&id=0`) directly over **Tailscale** or SSH forwarding when pulling weights from a training box.
