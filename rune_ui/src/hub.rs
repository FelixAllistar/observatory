use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub type Result<T> = std::result::Result<T, String>;
pub type Sample = [f32; 4]; // x, minimum, maximum, mean
pub type Series = BTreeMap<String, Vec<Sample>>;

#[derive(Default)]
pub struct Data {
    pub snapshot: std::sync::Arc<[u8]>,
    pub runs: Vec<Value>,
    pub boxes: usize,
    pub box_list: Vec<Value>,
    pub series: BTreeMap<String, Series>,
    pub scores: BTreeMap<String, f32>,
    pub focus: String,
    pub checkpoints: Vec<Value>,
    pub frame: Vec<u8>,
    pub report: String,
    pub view_spec: Option<Value>,
    pub experiments: Vec<Value>,
    pub metric: String,
}
fn now_unix_secs() -> f64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    }
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() / 1000.0
    }
}

pub fn final_score(r: &Value) -> Option<f32> {
    // Only runs that sent RUN_END (done/early_stop/nan/sig) have a real final_score;
    // running and timed-out/killed ("stopped") runs only have placeholder 0.
    match r["status"].as_str() {
        Some("running" | "stopped") | None => None,
        _ => r["final_score"].as_f64().map(|n| n as f32),
    }
}

struct Request<'a> {
    key: &'a str,
    hashes: Vec<&'a str>,
    buckets: usize,
    scores_only: bool,
}

// Keep Overview representative across groups and the run order, including
// the focused run for its tile. Curves always loads the entire selection.
fn overview_hashes<'a>(selected: &[&'a Value], focus: &'a str) -> Vec<&'a str> {
    const LIMIT: usize = 128;
    let mut hashes = vec![];
    if !focus.is_empty() {
        hashes.push(focus);
    }
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for &r in selected {
        if id(r) != focus {
            groups.entry(super::group(r)).or_default().push(id(r));
        }
    }
    let mut remaining = groups.values().map(Vec::len).sum::<usize>();
    for group in groups.values() {
        let count = ((LIMIT - hashes.len()) * group.len())
            .div_ceil(remaining)
            .min(group.len());
        hashes.extend((0..count).map(|i| group[i * group.len() / count]));
        remaining -= group.len();
    }
    hashes
}

pub fn field<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}
pub fn id(r: &Value) -> &str {
    field(r, "run_hash")
}
pub fn metrics(r: &Value) -> impl Iterator<Item = &str> {
    r["metrics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}
pub fn word(v: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(v.get(p..p.checked_add(4)?)?.try_into().ok()?))
}
pub fn wide(v: &[u8], p: usize) -> Option<u64> {
    Some(u64::from_le_bytes(v.get(p..p.checked_add(8)?)?.try_into().ok()?))
}

fn buckets(bytes: &[u8], n: usize) -> Result<Vec<Sample>> {
    if n > bytes.len() / 16 {
        return Err("Truncated buckets".into());
    }
    (0..n).map(|i| {
        let mut sample = [0.; 4];
        for (k, v) in sample.iter_mut().enumerate() {
            *v = f32::from_bits(word(bytes, 4 * (k * n + i)).ok_or("Missing sample")?);
        }
        let [_, lo, hi, mean] = sample;
        if !sample.iter().all(|v| v.is_finite()) || !(lo <= mean && mean <= hi) {
            return Err("Invalid bucket".into());
        }
        Ok(sample)
    }).collect()
}

pub fn valid_eval_frame(b: &[u8]) -> bool {
    if !(48..=2_097_168).contains(&b.len()) || &b[..5] != b"PUF1\x05"
        || word(b, 8) != Some((b.len() - 16) as u32) {
        return false;
    }
    let Some(dims) = word(b, 28) else { return false };
    let (w, h) = (dims & 65535, dims >> 16);
    let stride = match b[32] { 1 => 3, 2 | 3 => 4, _ => return false };
    w > 0 && h > 0 && w.checked_mul(h).and_then(|n| n.checked_mul(stride)) == Some((b.len()-48) as u32)
}

fn decode(mut bytes: &[u8], out: &mut Series) -> Result<()> {
    let mut pending = Series::new();
    let bad = "Invalid PFS1 series";
    if bytes.len() < 16 || &bytes[..4] != b"PFS1" {
        return Err(bad.into());
    }
    let count = word(bytes, 4).ok_or(bad)?;
    bytes = &bytes[16..];
    for _ in 0..count {
        if bytes.len() < 16 {
            return Err(bad.into());
        }
        let hash = format!("{:016x}", wide(bytes, 0).ok_or(bad)?);
        let n = word(bytes, 8).ok_or(bad)? as usize;
        bytes = &bytes[16..];
        if n > bytes.len() / 16 {
            return Err(bad.into());
        }
        let samples = buckets(bytes, n)?;
        pending.insert(hash, samples);
        bytes = &bytes[16 * n..];
    }
    if !bytes.is_empty() { return Err(bad.into()); }
    out.extend(pending);
    Ok(())
}
fn decode_run_series(mut bytes: &[u8]) -> Result<BTreeMap<String, Vec<Sample>>> {
    let bad = "Invalid PFS2 run series";
    if bytes.len() < 16 || &bytes[..4] != b"PFS2" {
        return Err(bad.into());
    }
    let count = word(bytes, 4).ok_or(bad)?;
    bytes = &bytes[16..];
    let mut out = BTreeMap::new();
    for _ in 0..count {
        if bytes.len() < 16 {
            return Err(bad.into());
        }
        let name_len = word(bytes, 0).ok_or(bad)? as usize;
        let n = word(bytes, 4).ok_or(bad)? as usize;
        bytes = &bytes[16..];
        if name_len > bytes.len() {
            return Err(bad.into());
        }
        let name = std::str::from_utf8(&bytes[..name_len])
            .map_err(|_| bad)?
            .to_owned();
        bytes = &bytes[name_len..];
        if n > bytes.len() / 16 {
            return Err(bad.into());
        }
        let samples = buckets(bytes, n)?;
        out.insert(name, samples);
        bytes = &bytes[16 * n..];
    }
    if !bytes.is_empty() { return Err(bad.into()); }
    Ok(out)
}
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
pub struct Hub {
    #[cfg(not(target_arch = "wasm32"))]
    pub host: String,
    pub token: String,
}
#[cfg(not(target_arch = "wasm32"))]
pub fn blocking<T>(f: impl Future<Output = T>) -> T {
    use std::task::{Context, Poll, Waker};
    // Native get() uses blocking I/O exclusively, on the worker thread.
    match std::pin::pin!(f).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(v) => v,
        Poll::Pending => unreachable!(),
    }
}
#[cfg(target_os = "windows")]
static HUB_STARTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn hub_starting() -> bool {
    #[cfg(target_os = "windows")]
    {
        HUB_STARTING.load(std::sync::atomic::Ordering::SeqCst)
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

pub fn clear_hub_starting() {
    #[cfg(target_os = "windows")]
    HUB_STARTING.store(false, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(target_os = "windows")]
pub fn run_wsl_puffertel(cmd: &str) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("wsl.exe")
        .args(["-e", "bash", "-lc", cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

#[cfg(target_os = "windows")]
fn try_autostart_wsl_hub(host: &str) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    if !(host.starts_with("127.0.0.1:") || host.starts_with("localhost:")) {
        return;
    }
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    HUB_STARTING.store(true, Ordering::SeqCst);
    run_wsl_puffertel("~/.local/bin/puffertel start");
}

impl Hub {
    #[cfg(not(target_arch = "wasm32"))]
    fn request(&self, path: &str, post: Option<&str>) -> std::io::Result<impl std::io::Read> {
        use std::{
            io::{BufRead, BufReader, Error, Write},
            net::TcpStream,
            time::Duration,
        };
        if path.contains(['\r', '\n']) || self.token.contains(['\r', '\n']) {
            return Err(Error::other("Invalid request"));
        }
        let mut s = match TcpStream::connect(&self.host) {
            Ok(stream) => stream,
            Err(e) => {
                #[cfg(target_os = "windows")]
                try_autostart_wsl_hub(&self.host);
                return Err(e);
            }
        };
        s.set_read_timeout(Some(Duration::from_secs(20)))?;
        let method = if post.is_some() { "POST" } else { "GET" };
        write!(
            s,
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
            self.host
        )?;
        if !self.token.is_empty() {
            write!(s, "Authorization: Bearer {}\r\n", self.token)?;
        }
        if let Some(json) = post {
            write!(
                s,
                "Origin: http://{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{json}",
                self.host,
                json.len()
            )?;
        } else {
            s.write_all(b"\r\n")?;
        }
        let mut body = BufReader::new(s);
        let mut line = String::new();
        body.read_line(&mut line)?;
        match line.split_whitespace().nth(1) {
            Some("200" | "201" | "202" | "204") => (),
            Some(code) => return Err(Error::other(format!("HTTP {code}"))),
            None => return Err(Error::other("No HTTP response")),
        }
        loop {
            line.clear();
            if body.read_line(&mut line)? == 0 || line == "\r\n" {
                break;
            }
        }
        Ok(body)
    }
    #[cfg(not(target_arch = "wasm32"))]
    async fn send(&self, path: &str, post: Option<&str>) -> Result<Vec<u8>> {
        use std::io::Read;
        let mut data = vec![];
        self.request(path, post)
            .and_then(|mut r| r.read_to_end(&mut data))
            .map_err(|e| e.to_string())?;
        Ok(data)
    }
    #[cfg(target_arch = "wasm32")]
    async fn send(&self, path: &str, post: Option<&str>) -> Result<Vec<u8>> {
        use wasm_bindgen_futures::JsFuture;
        let err = |e| format!("{e:?}");
        let opts = web_sys::RequestInit::new();
        if let Some(body) = post {
            opts.set_method("POST");
            opts.set_body(&body.into());
        }
        let req = web_sys::Request::new_with_str_and_init(path, &opts).map_err(err)?;
        if post.is_some() {
            req.headers()
                .set("Content-Type", "application/json")
                .map_err(err)?;
        }
        if !self.token.is_empty() {
            req.headers()
                .set("Authorization", &format!("Bearer {}", self.token))
                .map_err(err)?;
        }
        let resp: web_sys::Response =
            JsFuture::from(web_sys::window().unwrap().fetch_with_request(&req))
                .await
                .map_err(err)?
                .into();
        if !resp.ok() {
            return Err(format!("HTTP {}", resp.status()));
        }
        let buf = JsFuture::from(resp.array_buffer().map_err(err)?)
            .await
            .map_err(err)?;
        Ok(js_sys::Uint8Array::new(&buf).to_vec())
    }
    async fn get(&self, path: &str) -> Result<Vec<u8>> {
        self.send(path, None).await
    }
    pub async fn launch(&self, run: String, bin: String, ckpt_id: u64) -> Result<String> {
        let body =
            serde_json::json!({"run":run,"bin":bin,"ckpt_id":ckpt_id,"extra_args":["--headless"]});
        let bytes = self.send("/api/eval/start",Some(&body.to_string())).await
            .map_err(|e| match e.as_str() {
                "HTTP 403" => format!(
                    "Forbidden · Check admin access and add --eval-allow {bin} to enable remote eval launch"
                ),
                _ => format!("Eval launch failed · {e}"),
            })?;
        let reply: Value = serde_json::from_slice(&bytes).map_err(|_| "Invalid eval response")?;
        if let Some(pid) = reply["pid"].as_u64().or_else(|| reply.as_u64()) {
            Ok(format!("Started PID {pid}"))
        } else {
            Err(format!("Eval response · {reply}"))
        }
    }
    pub async fn add_box(
        &self,
        name: String,
        host: String,
        port: String,
        puf_dir: String,
        key: String,
    ) -> Result<()> {
        let body = serde_json::json!({
            "name": name,
            "host": host,
            "port": port,
            "puf_dir": puf_dir,
            "key": key,
        });
        self.send("/api/boxes/add", Some(&body.to_string())).await?;
        Ok(())
    }
    pub async fn remove_box(&self, name: String) -> Result<()> {
        let body = serde_json::json!({"name": name});
        self.send("/api/boxes/remove", Some(&body.to_string())).await?;
        Ok(())
    }
    pub async fn update_experiment(
        &self,
        id: String,
        hypothesis: String,
        result: String,
        status: String,
        note: String,
    ) -> Result<()> {
        let body = serde_json::json!({
            "id": id,
            "hypothesis": hypothesis,
            "result": result,
            "status": status,
            "note": note,
        });
        self.send("/api/experiments/update", Some(&body.to_string()))
            .await?;
        Ok(())
    }
    async fn json(&self, path: &str) -> Result<Value> {
        serde_json::from_slice(&self.get(path).await?).map_err(|e| e.to_string())
    }
    async fn series(&self, request: &Request<'_>, x: &str) -> Result<Series> {
        let mut lines = Series::new();
        for chunk in request.hashes.chunks(64) {
            let path = format!(
                "/api/series?runs={}&metric={}&x={x}&buckets={}",
                chunk.join(","),
                encode(request.key),
                request.buckets
            );
            decode(&self.get(&path).await?, &mut lines)?;
        }
        Ok(lines)
    }
    pub async fn load_run_wall(
        &self,
        hash: String,
        x: String,
        env_name: String,
        run_id: String,
        need_view: bool,
    ) -> Result<(String, String, BTreeMap<String, Vec<Sample>>, Option<Value>, Option<Vec<Value>>)> {
        let path = format!("/api/run_series?run={}&x={x}&buckets=48", encode(&hash));
        let cols = decode_run_series(&self.get(&path).await?)?;
        let view_spec = if need_view {
            let vpath = format!(
                "/api/view?env={}&run={}&hash={}",
                encode(&env_name),
                encode(&run_id),
                encode(&hash)
            );
            self.json(&vpath)
                .await
                .ok()
                .filter(|v| v["root"].is_object() || v["pages"].is_object())
        } else {
            None
        };
        let checkpoints = self
            .json(&format!("/api/checkpoints?run={}", encode(&hash)))
            .await
            .ok()
            .and_then(|v| v["checkpoints"].as_array().cloned());
        Ok((hash, x, cols, view_spec, checkpoints))
    }
    pub async fn load(
        &self,
        tab: usize,
        active_env: Option<String>,
        x: String,
        mut metric: String,
        axes: [String; 4],
        focus: String,
        grid_metrics: Vec<String>,
        baseline: Option<String>,
        prev_view: Option<(String, String, Option<Value>)>,
        mut selection: super::Selection,
        previous: Option<std::sync::Arc<[u8]>>,
    ) -> Result<Option<Data>> {
        // /runs is itself authenticated (401). Its descriptions include point
        // counts, latest axes, live scores, and statuses.
        let bytes = self.get("/api/runs").await?;
        if previous.as_deref() == Some(&bytes) {
            // Even if /api/runs didn't change, hot-reload ViewSpec JSON changes (e.g.
            // an agent updating a run's note banner, alert rules, or Ghost Baseline).
            let mut view_changed = false;
            if let Some((env_n, run_id, old_vs)) = prev_view {
                if !focus.is_empty() {
                    let vpath = format!(
                        "/api/view?env={}&run={}&hash={}",
                        encode(&env_n),
                        encode(&run_id),
                        encode(&focus)
                    );
                    let cur_vs = self
                        .json(&vpath)
                        .await
                        .ok()
                        .filter(|v| v["root"].is_object() || v["pages"].is_object());
                    if cur_vs != old_vs {
                        view_changed = true;
                    }
                }
            }
            if !view_changed {
                return Ok(None);
            }
        }
        let mut response: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let mut runs = std::mem::take(response["runs"].as_array_mut().ok_or("Invalid runs")?);
        let box_resp = self.json("/api/boxes").await.ok();
        let boxes_known = box_resp.is_some();
        let box_list = box_resp
            .and_then(|v| v["boxes"].as_array().cloned())
            .unwrap_or_default();
        let configured_boxes: BTreeSet<&str> = box_list
            .iter()
            .filter_map(|b| b["name"].as_str())
            .collect();
        // Demote un-ended runs immediately if their remote box was removed from boxes.conf,
        // or if wall-clock gap > 10m (State::seen_progress promotes live ticking runs back to running).
        let now = now_unix_secs();
        for run in &mut runs {
            if field(run, "box").starts_with("unix-") {
                let b = field(&run["cfg"], "base.box");
                run["box"] = serde_json::json!(if b.is_empty() { "local" } else { b });
            }
            if run["status"] == "running" {
                let bx = field(run, "box");
                let remote_gone = boxes_known
                    && !bx.is_empty()
                    && bx != "local"
                    && !configured_boxes.contains(bx);
                let start_ns = run["start_unix_ns"].as_u64().unwrap_or(0);
                let uptime = run["latest_uptime"].as_f64().unwrap_or(0.0);
                let stale = start_ns > 0
                    && now > 0.0
                    && (now - ((start_ns as f64 / 1e9) + uptime) > 600.0);
                if remote_gone || stale {
                    run["status"] = serde_json::json!("stopped");
                }
            }
        }
        // Prioritize active runs first, then newest start_unix_ns, then most steps.
        runs.sort_by(|a, b| {
            let a_active = a["status"] == "running";
            let b_active = b["status"] == "running";
            b_active
                .cmp(&a_active)
                .then_with(|| {
                    b["start_unix_ns"]
                        .as_u64()
                        .unwrap_or(0)
                        .cmp(&a["start_unix_ns"].as_u64().unwrap_or(0))
                })
                .then_with(|| {
                    b["latest_steps"]
                        .as_u64()
                        .unwrap_or(0)
                        .cmp(&a["latest_steps"].as_u64().unwrap_or(0))
                })
                .then_with(|| id(a).cmp(id(b)))
        });
        let boxes = if boxes_known { box_list.len() } else { 0 };
        selection.active_sweeps = super::compute_active_sweeps(&runs, &selection.hidden);
        let scope = active_env.as_deref();
        let keys = runs
            .iter()
            .filter(|r| scope.is_none_or(|e| field(r, "env") == e))
            .flat_map(metrics)
            .collect::<BTreeSet<_>>();
        if !keys.contains(metric.as_str())
            && let Some(k) = keys
                .get("env/score")
                .or_else(|| keys.get("score"))
                .or_else(|| keys.first())
        {
            metric = k.to_string()
        }
        let mut data = Data::default();
        if let Some(r) = runs
            .iter()
            .find(|r| id(r) == focus && selection.visible_in(r, scope))
            .or_else(|| {
                runs.iter()
                    .filter(|r| {
                        selection.visible_in(r, scope)
                            && !selection.excluded.contains(id(r))
                            && r["status"] == "running"
                            && r["latest_steps"].as_u64().unwrap_or(0) > 0
                    })
                    .max_by_key(|r| r["latest_steps"].as_u64().unwrap_or(0))
            })
            .or_else(|| {
                runs.iter()
                    .filter(|r| {
                        selection.visible_in(r, scope)
                            && r["status"] == "running"
                            && r["latest_steps"].as_u64().unwrap_or(0) > 0
                    })
                    .max_by_key(|r| r["latest_steps"].as_u64().unwrap_or(0))
            })
            .or_else(|| {
                runs.iter().find(|r| {
                    selection.visible_in(r, scope)
                        && !selection.excluded.contains(id(r))
                        && r["status"] == "running"
                })
            })
            .or_else(|| {
                runs.iter()
                    .find(|r| selection.visible_in(r, scope) && r["status"] == "running")
            })
            .or_else(|| {
                runs.iter()
                    .find(|r| selection.visible_in(r, scope) && r["has_eval"] == true)
            })
            .or_else(|| {
                runs.iter()
                    .find(|r| selection.visible_in(r, scope) && r["latest_steps"].as_u64().unwrap_or(0) > 0)
            })
            .or_else(|| runs.iter().find(|r| selection.visible_in(r, scope)))
        {
            let hash = id(r);
            let run_id = field(r, "run_id");
            let env_name = field(r, "env");
            data.focus = hash.into();
            let vpath = format!(
                "/api/view?env={}&run={}&hash={}",
                encode(env_name),
                encode(run_id),
                encode(hash)
            );
            if let Ok(v) = self.json(&vpath).await {
                if v["root"].is_object() || v["pages"].is_object() {
                    data.view_spec = Some(v);
                }
            }
            if let Ok(v) = self.json("/api/experiments").await {
                data.experiments = v["experiments"].as_array().cloned().unwrap_or_default();
            }
            if tab == 4 {
                let frame = self.get(&format!("/api/eval/latest?run={hash}")).await?;
                if valid_eval_frame(&frame) {
                    data.frame = frame;
                }
                let rpath = format!(
                    "/api/report?run={}&hash={}",
                    encode(run_id),
                    encode(hash)
                );
                if let Ok(v) = self.json(&rpath).await {
                    data.report = v["text"].as_str().unwrap_or_default().to_owned();
                }
            }
            if tab >= 1 {
                if let Ok(v) = self.json(&format!("/api/checkpoints?run={hash}")).await {
                    data.checkpoints = v["checkpoints"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                }
            }
        } else {
            if let Ok(v) = self.json("/api/experiments").await {
                data.experiments = v["experiments"].as_array().cloned().unwrap_or_default();
            }
        }
        let visible_env: Vec<_> = runs
            .iter()
            .filter(|r| selection.visible_in(r, scope))
            .collect();
        let selected: Vec<_> = visible_env
            .iter()
            .copied()
            .filter(|r| !selection.excluded.contains(id(r)))
            .collect();
        let mut jobs = vec![];
        let mut series = BTreeMap::new();
        let score_key = if keys.contains("env/score") {
            "env/score"
        } else {
            "score"
        };
        let mut missing = runs
            .iter()
            .filter(|r| r["latest_score"].is_null() && metrics(r).any(|k| k == score_key))
            .map(id)
            .collect::<BTreeSet<_>>();
        // Fetch full metric wall for focused + selected runs (up to 8) on Inspect/Curves,
        // and for active runs on Home/Overview so multi-run KPIs, Metrics Wall, and IR alerts stay live.
        let mut wall_runs: Vec<String> = Vec::new();
        if tab == 1 || tab == 2 {
            if !data.focus.is_empty() {
                wall_runs.push(data.focus.clone());
            }
            for r in &selected {
                let h = id(r);
                if wall_runs.len() >= 8 {
                    break;
                }
                if !wall_runs.iter().any(|x| x == h) {
                    wall_runs.push(h.to_owned());
                }
            }
        } else if tab == 0 || scope.is_none() {
            for r in &visible_env {
                if r["status"] == "running" && wall_runs.len() < 8 {
                    wall_runs.push(id(r).to_owned());
                }
            }
            if !data.focus.is_empty() && !wall_runs.iter().any(|h| h == &data.focus) {
                wall_runs.push(data.focus.clone());
            }
        }
        let mut wall_map: Vec<(String, BTreeMap<String, Vec<Sample>>)> = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        if wall_runs.len() > 1 {
            std::thread::scope(|sc| {
                let handles: Vec<_> = wall_runs
                    .iter()
                    .map(|wh| {
                        let wpath = format!("/api/run_series?run={}&x={x}&buckets=48", encode(wh));
                        let wh_c = wh.clone();
                        sc.spawn(move || {
                            let bytes = blocking(self.get(&wpath)).ok()?;
                            let cols = decode_run_series(&bytes).ok()?;
                            Some((wh_c, cols))
                        })
                    })
                    .collect();
                for h in handles {
                    if let Ok(Some(pair)) = h.join() {
                        wall_map.push(pair);
                    }
                }
            });
        } else {
            for wh in &wall_runs {
                let wpath = format!("/api/run_series?run={}&x={x}&buckets=48", encode(wh));
                if let Ok(bytes) = self.get(&wpath).await {
                    if let Ok(cols) = decode_run_series(&bytes) {
                        wall_map.push((wh.clone(), cols));
                    }
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        for wh in &wall_runs {
            let wpath = format!("/api/run_series?run={}&x={x}&buckets=48", encode(wh));
            if let Ok(bytes) = self.get(&wpath).await {
                if let Ok(cols) = decode_run_series(&bytes) {
                    wall_map.push((wh.clone(), cols));
                }
            }
        }
        // Resolve effective Ghost Baseline (ViewSpec IR `"baseline"` or manual pin)
        // so its series is always fetched even when unselected in the sidebar!
        let resolve_hash = |tok: &str| -> Option<String> {
            let t = tok.trim();
            if t.is_empty() {
                return None;
            }
            runs.iter()
                .find(|r| {
                    id(r) == t
                        || field(r, "run_id") == t
                        || (t.len() >= 6
                            && t.bytes().all(|b| b.is_ascii_hexdigit())
                            && id(r).starts_with(t))
                })
                .map(|r| id(r).to_owned())
        };
        let eff_baseline: Option<String> = baseline
            .as_deref()
            .and_then(resolve_hash)
            .or_else(|| {
                data.view_spec
                    .as_ref()
                    .and_then(|v| v["baseline"].as_str())
                    .and_then(resolve_hash)
            });
        let grid_set: BTreeSet<&str> = grid_metrics.iter().map(String::as_str).collect();
        for &key in &keys {
            let hero = tab == 1 && scope.is_some() && key == metric;
            let in_grid = tab == 2 && scope.is_some() && grid_set.contains(key);
            let ov_score = (tab == 0 || scope.is_none()) && key == score_key;
            let axis = tab == 3 && scope.is_some() && axes.iter().any(|a| a == key) && key != score_key;
            let (mut hashes, buckets): (Vec<&str>, usize) = if hero {
                (selected.iter().map(|r| id(r)).collect(), 512)
            } else if in_grid {
                (selected.iter().map(|r| id(r)).collect(), 256)
            } else if ov_score {
                (overview_hashes(&visible_env, &data.focus), 96)
            } else if axis {
                (visible_env.iter().map(|r| id(r)).collect(), 64)
            } else if (tab <= 2 || scope.is_none()) && !wall_map.is_empty() {
                series.entry(key.to_owned()).or_default();
                continue;
            } else {
                continue;
            };
            if hero || in_grid {
                if let Some(ref bh) = eff_baseline {
                    if let Some(br) = runs.iter().find(|r| id(r) == bh.as_str()) {
                        let bh_ref = id(br);
                        if !hashes.contains(&bh_ref) {
                            hashes.push(bh_ref);
                        }
                    }
                }
            }
            if key == score_key {
                for hash in &hashes {
                    missing.remove(hash);
                }
            }
            series.insert(key.to_owned(), Series::new());
            if !hashes.is_empty() {
                jobs.push(Request {
                    key,
                    hashes,
                    buckets,
                    scores_only: false,
                });
            }
        }
        for (wh, cols) in wall_map {
            for (k, samples) in cols {
                if k == score_key && !samples.is_empty() {
                    if let Some(last) = samples.last() {
                        data.scores.entry(wh.clone()).or_insert(last[3]);
                    }
                }
                let is_hi_res = (tab == 1 && k == metric) || (tab == 2 && grid_set.contains(k.as_str()));
                if !is_hi_res {
                    series.entry(k).or_default().insert(wh.clone(), samples);
                }
            }
        }
        // Do not mix sidebar-only fallback lines into the plotted selection.
        // scores_only only needs the latest bucket, not 256 buckets per run.
        if !missing.is_empty() {
            jobs.push(Request {
                key: score_key,
                hashes: missing.into_iter().collect(),
                buckets: 2,
                scores_only: true,
            });
        }
        let mut store = |job: &Request<'_>, lines: Series| {
            if !job.scores_only {
                series.insert(job.key.to_string(), lines);
            } else {
                data.scores.extend(
                    lines
                        .into_iter()
                        .filter_map(|(hash, v)| Some((hash, v.last()?[3]))),
                );
            }
        };
        // Keep fan-out bounded even for runs with hundreds of custom metrics.
        #[cfg(not(target_arch = "wasm32"))]
        for batch in jobs.chunks(12) {
            std::thread::scope(|scope| -> Result<()> {
                let handles = batch
                    .iter()
                    .map(|job| {
                        let x = &x;
                        (job, scope.spawn(move || blocking(self.series(job, x))))
                    })
                    .collect::<Vec<_>>();
                for (job, handle) in handles {
                    store(job, handle.join().map_err(|_| "Series worker failed")??);
                }
                Ok(())
            })?;
        }
        #[cfg(target_arch = "wasm32")]
        for job in jobs {
            store(&job, self.series(&job, &x).await?);
        }
        Ok(Some(Data {
            snapshot: bytes.into(),
            runs,
            series,
            boxes,
            box_list,
            metric,
            ..data
        }))
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn download(&self, path: String, name: String, size: Option<u64>) -> Result<String> {
        let mut reader = self.request(&path, None).map_err(|e| e.to_string())?;
        let mut file = std::fs::File::create_new(&name).map_err(|e| e.to_string())?;
        match std::io::copy(&mut reader, &mut file) {
            Ok(n) if size.is_none_or(|expected| n == expected) => (),
            result => {
                let _ = std::fs::remove_file(&name);
                return Err(result
                    .err()
                    .map_or("Incomplete checkpoint".into(), |e| e.to_string()));
            }
        }
        Ok(format!("Saved {name}"))
    }
    #[cfg(target_arch = "wasm32")]
    pub async fn download(&self, path: String, name: String, size: Option<u64>) -> Result<String> {
        use wasm_bindgen::JsCast;
        use web_sys::{Blob, HtmlAnchorElement, Url};
        let bytes = self.get(&path).await?;
        if size.is_some_and(|n| n != bytes.len() as u64) {
            return Err("Incomplete checkpoint".into());
        }
        let parts = js_sys::Array::new();
        parts.push(&js_sys::Uint8Array::from(bytes.as_slice()));
        let err = |e| format!("{e:?}");
        let url = Url::create_object_url_with_blob(
            &Blob::new_with_u8_array_sequence(&parts).map_err(err)?,
        )
        .map_err(err)?;
        let link: HtmlAnchorElement = web_sys::window()
            .unwrap()
            .document()
            .unwrap()
            .create_element("a")
            .map_err(err)?
            .unchecked_into();
        link.set_href(&url);
        link.set_download(&name);
        link.click();
        let _ = Url::revoke_object_url(&url);
        Ok(format!("Downloaded {name}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overview_sampling_preserves_focus_and_groups() {
        let runs = (0..500)
            .map(|i| serde_json::json!({"run_hash":i.to_string(),"env":if i<490 {"a"} else {"b"}}))
            .collect::<Vec<_>>();
        let selected = runs.iter().collect::<Vec<_>>();
        let hashes = overview_hashes(&selected, "489");
        assert_eq!(hashes.iter().collect::<BTreeSet<_>>().len(), 128);
        assert!(hashes.contains(&"489"));
        assert!(hashes.contains(&"490"));
        assert_eq!(overview_hashes(&selected[..50], "49").len(), 50);
    }
    #[test]
    fn pfs2_decodes_named_columns() {
        let name = b"env/score";
        let mut bytes = b"PFS2".to_vec();
        for n in [1u32, 48, 0, name.len() as u32, 2, 100, 0] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend(name);
        for v in [10f32, 20., 1., 2., 5., 6., 3., 4.] {
            bytes.extend(v.to_le_bytes());
        }
        let out = decode_run_series(&bytes).unwrap();
        assert_eq!(out["env/score"][1], [20., 2., 6., 4.]);
        bytes.push(0);
        assert!(decode_run_series(&bytes).is_err());
        bytes.pop();
        for n in 0..bytes.len() {
            assert!(decode_run_series(&bytes[..n]).is_err());
        }
    }

    #[test]
    fn pfs_arrays_preserve_hash_and_reject_truncation() {
        let mut bytes = b"PFS1".to_vec();
        for n in [1u32, 512, 0, 17, 0, 2, 100] {
            bytes.extend(n.to_le_bytes());
        }
        for v in [1f32, 2., 4., 5., 8., 9., 6., 7.] {
            bytes.extend(v.to_le_bytes());
        }
        let mut out = Series::new();
        decode(&bytes, &mut out).unwrap();
        assert_eq!(out["0000000000000011"][1], [2., 5., 9., 7.]);
        for n in 0..bytes.len() {
            assert!(decode(&bytes[..n], &mut out).is_err());
        }
        bytes.push(0);
        assert!(decode(&bytes, &mut out).is_err());
        bytes.pop();
        for bad in [f32::NAN, f32::INFINITY, -1.] {
            bytes[56..60].copy_from_slice(&bad.to_le_bytes());
            assert!(decode(&bytes, &mut out).is_err());
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "launch_tests.rs"]
mod launch_tests;
