import Base
import ./wire.bend as W
import ./puf1.bend as P

type Axis is Data:
    X{steps: String, uptime: F32, epoch: U32}

type Mark is Data:
    M{steps: F32, uptime: F32, epoch: U32}

def axis(+p: W.Bytes) -> Axis:
    X{W.wide(p), W.fp(W.skip(p, 8)), W.word(W.skip(p, 12))}

def mark(x: Axis) -> Mark:
    X{s, u, e} = x
    M{Maybe.default(&2, F32, F32.read(s), 0.0), u, e}

def coord(x: Mark, +mode: String) -> F32:
    M{s, u, e} = x
    Bool.pick(F32, String.eq(mode, "epoch"), U32.to_f32(e),
        Bool.pick(F32, String.eq(mode, "uptime"), u, s))

type Bucket is Data:
    B{first: Mark, last: Mark, size: U32, count: U32, lo: F32, hi: F32, mean: F32}

type Tree is Data:
    Node{summary: Bucket, children: List<&2, Tree>}

def Forest() -> Data:
    List<&2, Tree>

def finite(f: F32) -> Bool:
    ((F32.bits(f) .&. 2139095040) < 2139095040 : U32)

def merge(a: Bucket, b: Bucket) -> Bucket:
    B{x, _, n, +i, +l, +h, +v} = a
    B{_, y, m, +j, +r, +s, +w} = b
    +k = (i + j : U32)
    +left = U32.is_eq(i, 0)
    +right = U32.is_eq(j, 0)
    +lo = Bool.pick(F32, left, r, Bool.pick(F32, right, l, F32.min(l, r)))
    +hi = Bool.pick(F32, left, s, Bool.pick(F32, right, h, F32.max(h, s)))
    avg = F32.lerp(v, w, (U32.to_f32(j) / U32.to_f32(U32.max(k, 1)) : F32))
    B{x, y, (n + m : U32), k, lo, hi,
        Bool.pick(F32, left, w, Bool.pick(F32, right, v, F32.clamp(avg, lo, hi)))}

def summary(t: Tree) -> Bucket:
    Node{b, _} = t
    b

def width(b: Bucket) -> U32:
    B{_, _, n, _, _, _, _} = b
    n

# Binary carry. Only completed pairs create parents. Each node is built once.
# Past 1024 rows on a run, fold raw sub-8-row leaves into exact summary buckets
# (keeping frames.log on disk 100% lossless) so RAM stays bounded.
@unsafe def carry(xs: Forest, +t: Tree, +compact: Bool) -> Forest:
    match xs:
        case Nil{}:
            [t]
        case Con{+h, tail}:
            combine(h, tail, t, compact, U32.is_eq(width(summary(h)), width(summary(t))))

@unsafe def combine(+h: Tree, xs: Forest, +t: Tree, +compact: Bool, same: Bool) -> Forest:
    match same:
        case True{}:
            +w = width(summary(h))
            kids = Bool.pick(List<&2, Tree>, compact && (w < 8 : U32), [], [h, t])
            carry(xs, Node{merge(summary(h), summary(t)), kids}, compact)
        case False{}:
            t <> h <> xs

type Column is Data:
    Col{id: U32, name: String, roots: Forest}

def Columns() -> Data:
    List<&2, Column>

def register(cs: Columns, +id: U32, +key: String) -> Columns:
    match cs:
        case Nil{}:
            [Col{id, key, []}]
        case Con{Col{+i, +k, +ts}, +t}:
            Bool.pick(Columns, String.eq(k, key), Col{id, k, ts} <> t,
                Col{Bool.pick(U32, U32.is_eq(id, i), 1023, i), k, ts} <> register(t, id, key))

def schema(n: Nat, +p: W.Bytes, +id: U32, cs: Columns) -> Columns:
    match n:
        case 0n:
            cs
        case 1n+m:
            +size = W.short(p)
            +body = W.skip(p, 2)
            name = W.text(W.take(body, size))
            schema(m, W.skip(body, size), (id + 1 : U32), register(cs, id, name))

def narrow(+p: W.Bytes) -> F32:
    +hi = W.word(W.skip(p, 4))
    +exp = ((hi >> 20n) .&. 2047 : U32)
    sign = (hi .&. 2147483648 : U32)
    frac = (((hi .&. 1048575) << 3n) .|. (W.word(p) >> 29n) : U32)
    v = (((exp - 896) << 23n) .|. frac : U32)
    W.float((sign .|. Bool.pick(U32, (exp <= 896 : U32), 0,
        Bool.pick(U32, (exp >= 1151 : U32), 2139095040, v)) : U32))

def row(n: Nat, +p: W.Bytes, +i: U32, +sparse: Bool, +wide: Bool,
    a: Array<U32>) -> Array<U32>:
    match n:
        case 0n:
            a
        case 1n+m:
            id = Bool.pick(U32, sparse, W.short(p), i)
            +v = W.skip(p, Bool.pick(U32, sparse, 2, 0))
            a[id] <- Bool.pick(U32, wide, F32.bits(narrow(v)), W.word(v))
            row(m, W.skip(v, Bool.pick(U32, wide, 8, 4)), (i + 1 : U32), sparse, wide, a)

@unsafe def insert(cs: Columns, +x: Mark, a: Array<U32>, +compact: Bool) -> Columns:
    match cs:
        case Nil{}:
            []
        case Con{Col{+id, k, ts}, t}:
            add_column(a[id], id, k, ts, t, x, compact)

@unsafe def add_column(pair: Array<U32> & U32, id: U32, k: String, ts: Forest,
    t: Columns, +x: Mark, +compact: Bool) -> Columns:
    (a, bits) = pair
    +v = W.float(bits)
    b = {B{x, x, 1, Bool.to_u32(finite(v)), v, v, v} : Bucket}
    Col{id, k, carry(ts, Node{b, []}, compact)} <> insert(t, x, a, compact)

type Frame is Data:
    Frame{kind: U32, flags: U32, aux: U32, seq: U32, data: W.Bytes}

def config(n: Nat, +p: W.Bytes) -> List<&2, String>:
    match n:
        case 0n:
            []
        case 1n+m:
            +k = W.short(p)
            +v = W.short(W.skip(p, 2))
            +body = W.skip(p, 4)
            key = W.quote(W.text(W.take(body, k)))
            val = W.quote(W.text(W.take(W.skip(body, k), v)))
            (key ++ ":" ++ val) <> config(m, W.skip(body, (k + v : U32)))

def info(+p: W.Bytes, box: String) -> String:
    +a = W.short(W.skip(p, 16))
    +b = W.short(W.skip(p, 18))
    +c = W.short(W.skip(p, 20))
    n = W.short(W.skip(p, 22))
    +env = W.skip(p, 24)
    +rid = W.skip(env, a)
    +host = W.skip(rid, b)
    cfg = config(U32.to_nat(n), W.skip(host, c))
    "\"run_id\":" ++ W.quote(W.text(W.take(rid, b))) ++
    ",\"env\":" ++ W.quote(W.text(W.take(env, a))) ++
    ",\"host\":" ++ W.quote(W.text(W.take(host, c))) ++
    ",\"box\":" ++ W.quote(box) ++
    ",\"start_unix_ns\":" ++ W.wide(W.skip(p, 8)) ++
    ",\"cfg\":{" ++ String.join(cfg, ",") ++ "}"

type Checkpoint is Data:
    Ck{path: String, json: String}

def checkpoint(+p: W.Bytes, hash: String, +id: String) -> Checkpoint:
    +n = W.short(W.skip(p, 12))
    m = W.short(W.skip(p, 14))
    +body = W.skip(p, 32)
    +path = W.text(W.take(body, n))
    tag = W.text(W.take(W.skip(body, n), m))
    Ck{path, "{\"id\":" ++ id ++ ",\"path\":" ++ W.quote(path) ++
        ",\"tag\":" ++ W.quote(tag) ++ ",\"agent_steps\":" ++ W.wide(p) ++
        ",\"epoch\":" ++ U32.show(W.word(W.skip(p, 8))) ++
        ",\"file_bytes\":" ++ W.wide(W.skip(p, 16)) ++
        ",\"mtime_ns\":" ++ W.wide(W.skip(p, 24)) ++
        ",\"download_url\":\"/api/checkpoints/download?run=" ++ hash ++ "&id=" ++ id ++ "\"}"}

type Run is Data:
    Run{hash: String, raw: W.Bytes, meta: String, seq: U32, drops: U32,
        count: U32, latest: Axis, end: W.Bytes, cols: Columns,
        ck: List<&2, Checkpoint>, eval: W.Bytes}

def Runs() -> Data:
    List<&2, Run>

def empty() -> Run:
    Run{"", [], "", 0, 0, 0, X{"0", 0.0, 0}, [], [], [], []}

def hash(r: Run) -> String:
    Run{h, _, _, _, _, _, _, _, _, _, _} = r
    h

def find(rs: Runs, +key: String) -> Run:
    match rs:
        case Nil{}:
            empty()
        case Con{+h, t}:
            Bool.pick(Run, String.eq(hash(h), key), h, find(t, key))

def put(rs: Runs, +r: Run) -> Runs:
    match rs:
        case Nil{}:
            [r]
        case Con{+h, +t}:
            Bool.pick(Runs, String.eq(hash(h), hash(r)), r <> t, h <> put(t, r))

@unsafe def next(r: Run, +f: Frame, +box: String, kind: U32) -> Run:
    Run{+h, raw, meta, +prev, drops, count, latest, end, cols, ck, eval} = r
    Frame{_, +flags, +aux, +seq, +p} = f
    gap = (drops + Bool.pick(U32, String.is_empty(h), 0, P.seq_gap_u32(prev, seq)) : U32)
    advance(h, raw, meta, gap, count, latest, end, cols, ck, eval, flags, aux,
        seq, p, box, kind)

def advance(+h: String, raw: W.Bytes, meta: String, gap: U32, +count: U32, latest: Axis,
    end: W.Bytes, cols: Columns, +ck: List<&2, Checkpoint>, eval: W.Bytes, +flags: U32,
    +aux: U32, +seq: U32, +p: W.Bytes, box: String, kind: U32) -> Run:
    match kind:
        case 1:
            +key = W.take(p, 8)
            details = info(p, W.first(W.split(box, '|')))
            Run{W.hex(key), key, details, seq, gap, count, latest, [], cols, ck, eval}
        case 2:
            cs = schema(U32.to_nat(W.short(W.skip(p, 2))), W.skip(p, 4), W.short(p), cols)
            Run{h, raw, meta, seq, gap, count, latest, end, cs, ck, eval}
        case 3:
            sparse = U32.is_ne((flags .&. 2 : U32), 0)
            wide = U32.is_ne((flags .&. 1 : U32), 0)
            a = row(U32.to_nat(aux), W.skip(p, 16), 0, sparse, wide, [2143289344 : U32^10n])
            +x = axis(p)
            Run{h, raw, meta, seq, gap, (count + 1 : U32), x, [], insert(cols, mark(x), a, (count >= 1024 : U32)), ck, eval}
        case 4:
            c = checkpoint(p, h, Nat.show(List.length(&2, Checkpoint, ck)))
            cs = List.append(&2, Checkpoint, ck, [c])
            Run{h, raw, meta, seq, gap, count, latest, end, cols, cs, eval}
        case 5:
            tag = (5 + flags * 256 + aux * 65536 : U32)
            b = W.pack(P.magic_puf1(), W.pack(tag, W.pack(W.len(p), W.pack(seq, p))))
            Run{h, raw, meta, seq, gap, count, latest, end, cols, ck, b}
        case _:
            Run{h, raw, meta, seq, gap, count, axis(p), p, cols, ck, eval}

def apply(+r: Run, +f: Frame, box: String, newer: Bool, kind: U32) -> Run:
    match newer:
        case False{}:
            r
        case True{}:
            next(r, f, box, kind)

def update(+r: Run, +f: Frame, box: String) -> Run:
    Run{h, _, _, prev, _, _, _, _, _, _, _} = r
    Frame{k, _, _, seq, _} = f
    apply(r, f, box, String.is_empty(h) || (seq > prev : U32), k)

def lengths(n: Nat, +p: W.Bytes, +left: U32, +cfg: Bool) -> Bool:
    match n:
        case 0n:
            U32.is_eq(left, 0)
        case 1n+m:
            +size = (W.short(p) + Bool.pick(U32, cfg, (4 + W.short(W.skip(p, 2)) : U32), 2) : U32)
            (size <= left : U32) && lengths(m, W.skip(p, size), (left - size : U32), cfg)

def sparse_ids(n: Nat, +p: W.Bytes, +stride: U32) -> Bool:
    match n:
        case 0n:
            True{}
        case 1n+m:
            (W.short(p) < 1023 : U32) && sparse_ids(m, W.skip(p, stride), stride)

def valid(kind: U32, +p: W.Bytes, +n: U32, +flags: U32, +aux: U32) -> Bool:
    match kind:
        case 1:
            a = W.short(W.skip(p, 16))
            b = W.short(W.skip(p, 18))
            c = W.short(W.skip(p, 20))
            +off = (24 + a + b + c : U32)
            +num = W.short(W.skip(p, 22))
            (off <= n : U32) && (num <= 4096 : U32) &&
                lengths(U32.to_nat(num), W.skip(p, off), (n - off : U32), True{})
        case 2:
            +num = W.short(W.skip(p, 2))
            ((W.short(p) + num) <= 1023 : U32) &&
                lengths(U32.to_nat(num), W.skip(p, 4), (n - 4 : U32), False{})
        case 3:
            size = Bool.pick(U32, U32.is_eq((flags .&. 1 : U32), 1), 8, 4)
            sparse = (flags .&. 2 : U32)
            +stride = (size + sparse : U32)
            (aux <= 1023 : U32) && U32.is_eq(n, (16 + aux * stride : U32)) &&
                (U32.is_eq((flags .&. 2 : U32), 0) ||
                sparse_ids(U32.to_nat(U32.min(1023, aux)), W.skip(p, 16), stride))
        case 4:
            U32.is_eq(n, (32 + W.short(W.skip(p, 12)) + W.short(W.skip(p, 14)) : U32))
        case 5:
            Bool.not(U32.is_eq(W.at(p, 16), 3)) ||
                U32.is_eq(n, (32 + W.short(W.skip(p, 12)) * W.short(W.skip(p, 14)) * 4 : U32))
        case _:
            True{}

type Batch is Data:
    Batch{used: U32, key: String, runs: Runs}

@unsafe def ingest(+b: W.Bytes, +left: U32, source: String, key: String, rs: Runs,
    used: U32) -> Batch:
    +kind = W.at(b, 4)
    +flags = W.at(b, 5)
    +aux = W.short(W.skip(b, 6))
    +n = W.word(W.skip(b, 8))
    ok = P.validate_header(W.word(b), kind, flags, aux, n) && (left >= n + 16 : U32)
    frame(b, left, source, key, rs, used, kind, flags, aux, n, ok)

@unsafe def frame(+b: W.Bytes, left: U32, box: String, key: String, rs: Runs, used: U32,
    +k: U32, +fl: U32, +aux: U32, +n: U32, ok: Bool) -> Batch:
    match ok:
        case False{}:
            Batch{used, key, rs}
        case True{}:
            +body = W.skip(b, 16)
            +p = W.take(body, n)
            +id = Bool.pick(String, U32.is_eq(k, 1), W.hex(W.take(p, 8)), key)
            f = {Frame{k, fl, aux, W.word(W.skip(b, 12)), p} : Frame}
            accept(W.skip(body, n), left, box, id, rs, used, f, (n + 16 : U32),
                valid(k, p, n, fl, aux) && Bool.not(String.is_empty(id)))

@unsafe def accept(b: W.Bytes, left: U32, +box: String, +key: String, +rs: Runs,
    used: U32, f: Frame, +n: U32, ok: Bool) -> Batch:
    match ok:
        case False{}:
            Batch{used, key, rs}
        case True{}:
            r = update(find(rs, key), f, box)
            ingest(b, (left - n : U32), box, key, put(rs, r), (used + n : U32))

def names(cs: Columns) -> List<&2, String>:
    match cs:
        case Nil{}:
            []
        case Con{Col{_, name, _}, t}:
            W.quote(name) <> names(t)

def status(end: W.Bytes, +reason: U32) -> String:
    match end:
        case Nil{}:
            "running"
        case _:
            Maybe.default(&2, String, List.get(&2, String, ["done", "early_stop", "nan", "sig"],
                U32.to_nat(reason)), "done")

def number(+f: F32) -> String:
    Bool.pick(String, finite(f), F32.show(f), "null")

def describe(r: Run) -> String:
    Run{h, _, meta, _, drops, count, X{s, u, e}, +end, cols, ck, +eval} = r
    +reason = W.word(W.skip(end, 16))
    "{\"run_hash\":" ++ W.quote(h) ++ "," ++ meta ++
    ",\"status\":" ++ W.quote(status(end, reason)) ++
    ",\"exit_reason\":" ++ U32.show(reason) ++
    ",\"final_score\":" ++ number(W.fp(W.skip(end, 20))) ++
    ",\"latest_steps\":" ++ s ++ ",\"latest_uptime\":" ++ number(u) ++
    ",\"latest_epoch\":" ++ U32.show(e) ++ ",\"total_points\":" ++ U32.show(count) ++
    ",\"drops\":" ++ U32.show(drops) ++ ",\"metrics\":[" ++ String.join(names(cols), ",") ++
    "],\"num_checkpoints\":" ++ Nat.show(List.length(&2, Checkpoint, ck)) ++
    ",\"has_eval\":" ++ Bool.pick(String, List.is_empty(&2, U32, eval), "false", "true") ++
    ",\"eval_seq\":" ++ U32.show(W.word(W.skip(eval, 12))) ++ "}"

def descriptions(rs: Runs) -> List<&2, String>:
    match rs:
        case Nil{}:
            []
        case Con{r, t}:
            describe(r) <> descriptions(t)

def metric(cs: Columns, +key: String) -> Forest:
    match cs:
        case Nil{}:
            []
        case Con{Col{_, k, ts}, t}:
            Bool.pick(Forest, String.eq(key, k), ts, metric(t, key))

type Zoom is Data:
    Zoom{axis: String, lo: F32, hi: F32}

def inside(b: Bucket, z: Zoom) -> U32:
    B{a, e, _, _, _, _, _} = b
    Zoom{+mode, +lo, +hi} = z
    +x = coord(a, mode)
    +y = coord(e, mode)
    Bool.pick(U32, (x > hi : F32) || (y < lo : F32), 0,
        Bool.pick(U32, (x >= lo : F32) && (y <= hi : F32), 1, 2))

def Buckets() -> Data:
    List<&2, Bucket>

@unsafe def select(ts: Forest, +z: Zoom, +size: U32, tail: Buckets) -> Buckets:
    match ts:
        case Nil{}:
            tail
        case Con{Node{+b, kids}, rest}:
            go(b, kids, z, size, select(rest, z, size, tail), inside(b, z),
                (width(b) <= size : U32))

@unsafe def go(b: Bucket, kids: Forest, z: Zoom, size: U32, tail: Buckets,
    state: U32, small: Bool) -> Buckets:
    match state small:
        case 0 _:
            tail
        case 1 True{}:
            b <> tail
        case _ _:
            select(kids, z, size, tail)

def span(bs: Buckets) -> U32:
    match bs:
        case Nil{}:
            0
        case Con{h, t}:
            (width(h) + span(t) : U32)

def pairs(bs: Buckets) -> Buckets:
    match bs:
        case Con{a, Con{b, t}}:
            merge(a, b) <> pairs(t)
        case Con{a, Nil{}}:
            [a]
        case Nil{}:
            []

@unsafe def fit(+bs: Buckets, +target: U32) -> Buckets:
    shrink(bs, target, (U32.from_nat(List.length(&2, Bucket, bs)) > target : U32))

@unsafe def shrink(bs: Buckets, target: U32, big: Bool) -> Buckets:
    match big:
        case False{}:
            bs
        case True{}:
            fit(pairs(bs), target)

def level(n: Nat, +points: U32, +target: U32) -> U32:
    match n:
        case 0n:
            1
        case 1n+m:
            Bool.pick(U32, (points <= target : U32), 1,
                (2 * level(m, (points / 2 : U32), target) : U32))

@unsafe def component(b: Bucket, +mode: String, field: U32) -> F32:
    B{a, e, _, _, l, h, v} = b
    part(l, h, v, a, e, mode, field)

def part(l: F32, h: F32, v: F32, a: Mark, e: Mark, +mode: String, field: U32) -> F32:
    match field:
        case 0:
            F32.lerp(coord(a, mode), coord(e, mode), 0.5)
        case 1:
            l
        case 2:
            h
        case _:
            v

def write(bs: Buckets, +mode: String, +field: U32, tail: W.Bytes) -> W.Bytes:
    match bs:
        case Nil{}:
            tail
        case Con{b, t}:
            W.pack(F32.bits(component(b, mode, field)), write(t, mode, field, tail))

def block(r: Run, key: String, +z: Zoom, +target: U32, +mode: String, tail: W.Bytes) -> W.Bytes:
    Run{_, raw, _, _, _, n, _, _, cs, _, _} = r
    +ts = List.reverse(&2, Tree, metric(cs, key))
    size = level(31n, span(select(ts, z, 4294967295, [])), target)
    +bs = fit(select(ts, z, size, []), target)
    data = write(bs, mode, 0, write(bs, mode, 1, write(bs, mode, 2, write(bs, mode, 3, tail))))
    W.cat(raw, W.pack(U32.from_nat(List.length(&2, Bucket, bs)), W.pack(n, data)))

def blocks(rs: Runs, +key: String, +z: Zoom, +target: U32, +mode: String) -> W.Bytes:
    match rs:
        case Nil{}:
            []
        case Con{r, t}:
            block(r, key, z, target, mode, blocks(t, key, z, target, mode))

def matching(ids: List<&2, String>, +rs: Runs) -> Runs:
    match ids:
        case Nil{}:
            []
        case Con{id, t}:
            +r = find(rs, id)
            +rest = matching(t, rs)
            Bool.pick(Runs, String.is_empty(hash(r)), rest, r <> rest)

def series(rs: Runs, +q: W.Fields) -> W.Bytes:
    +sel = matching(String.split(W.get(q, "runs"), ','), rs)
    +mode = W.get(q, "x")
    +target = U32.max(1, U32.min(4096, W.num(W.get(q, "buckets"), 512)))
    lo = Maybe.default(&2, F32, F32.read(W.get(q, "x_min")), W.float(4286578688))
    hi = Maybe.default(&2, F32, F32.read(W.get(q, "x_max")), W.float(2139095040))
    data = blocks(sel, W.get(q, "metric"), Zoom{mode, lo, hi}, target, mode)
    count = U32.from_nat(List.length(&2, Run, sel))
    W.pack(827541072, W.pack(count, W.pack(target, W.pack(0, data))))

def full_zoom(+mode: String) -> Zoom:
    Zoom{mode, W.float(4286578688), W.float(2139095040)}

def run_col(+name: String, +ts: Forest, +n: U32, +target: U32, +mode: String, tail: W.Bytes) -> W.Bytes:
    +size = level(31n, n, target)
    +bs = fit(select(List.reverse(&2, Tree, ts), full_zoom(mode), size, []), target)
    +nb = W.bytes(name)
    data = write(bs, mode, 0, write(bs, mode, 1, write(bs, mode, 2, write(bs, mode, 3, tail))))
    W.pack(W.len(nb), W.pack(U32.from_nat(List.length(&2, Bucket, bs)),
        W.pack(n, W.pack(0, W.cat(nb, data)))))

def run_cols(cs: Columns, +n: U32, +target: U32, +mode: String) -> W.Bytes:
    match cs:
        case Nil{}:
            []
        case Con{Col{_, name, ts}, t}:
            run_col(name, ts, n, target, mode, run_cols(t, n, target, mode))

def run_series_of(r: Run, +target: U32, +mode: String) -> W.Bytes:
    Run{+h, _, _, _, _, n, _, _, +cs, _, _} = r
    +count = Bool.pick(U32, String.is_empty(h), 0, U32.from_nat(List.length(&2, Column, cs)))
    data = Bool.pick(W.Bytes, String.is_empty(h), [], run_cols(cs, n, target, mode))
    W.pack(844318288, W.pack(count, W.pack(target, W.pack(0, data))))

def run_series(rs: Runs, +q: W.Fields) -> W.Bytes:
    +mode = W.get(q, "x")
    +target = U32.max(1, U32.min(512, W.num(W.get(q, "buckets"), 48)))
    run_series_of(find(rs, W.get(q, "run")), target, mode)
