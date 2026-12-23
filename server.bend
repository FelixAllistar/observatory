import Base
import ./wire.bend as W
import ./store.bend as S
import ./security.bend as Sec

def Res(-A: Type) -> Type:
    Result<&1, &1, U32 & String, A>

def unix(path: String) -> IO(Res(Listener)):
    import "./effs/posix.c"
    import "./effs/posix.js"

def peer(sock: Socket) -> IO(Socket & U32):
    import "./effs/posix.c"
    import "./effs/posix.js"

def real(path: String, file: U32) -> IO(String):
    import "./effs/posix.c"
    import "./effs/posix.js"

def trim_file(path: String, size: U32) -> IO(Res(Unit)):
    import "./effs/posix.c"
    import "./effs/posix.js"

def Args() -> Data:
    List<&2, String>

def flag(xs: Args, +key: String) -> Bool:
    match xs:
        case Nil{}:
            False{}
        case Con{h, t}:
            String.eq(h, key) || flag(t, key)

def env_result(r: Res(String), d: String) -> String:
    match r:
        case Done{v}:
            W.fallback(v, d)
        case _:
            d

def env(k: String, d: String) -> IO(String):
    do IO<String>:
        r : Res(String) <- IO.get_env(k)
        return env_result(r, d)

def finish_read(p: File & Res(W.Bytes)) -> IO(W.Bytes):
    match p:
        case (f, Done{b}):
            do IO<W.Bytes>:
                File.close(f)
                return b
        case (f, Fail{_}):
            do IO<W.Bytes>:
                File.close(f)
                return []

def opened(r: Res(File), off: U32, n: U32) -> IO(W.Bytes):
    match r:
        case Fail{_}:
            IO.pure(W.Bytes, [])
        case Done{f}:
            do IO<W.Bytes>:
                p : File & Res(W.Bytes) <- File.read_at(f, off, n)
                finish_read(p)

def load(path: String, off: U32, n: U32) -> IO(W.Bytes):
    do IO<W.Bytes>:
        r : Res(File) <- File.open(path, "r")
        opened(r, off, n)

def written(p: File & Res(Unit)) -> IO(Unit):
    (f, r) = p
    do IO<Unit>:
        File.close(f)
        IO.pass(Unit, r)

def save(path: String, mode: String, b: W.Bytes) -> IO(Unit):
    do IO<Unit>:
        f : File <- IO.try(File, File.open(path, mode))
        p : File & Res(Unit) <- File.write_bytes(f, b)
        written(p)

def Output() -> Type:
    U32 & (String & String)

def output(r: Res(Output)) -> IO(String):
    match r:
        case Done{(0, (s, _))}:
            IO.pure(String, s)
        case Done{(_, (_, err))}:
            do IO<String>:
                IO.print_err(err)
                return ""
        case Fail{(_, err)}:
            do IO<String>:
                IO.print_err(err)
                return ""

def command(bin: String, args: List<String>) -> IO(String):
    do IO<String>:
        r : Res(Output) <- Process.run(bin, args, "", 4194304, 30000)
        output(r)

type Config is Data:
    Cfg{args: Args, file: String, admin: String, read: String, root: String, hook: String}

type State is Data:
    Db{runs: S.Runs, sources: W.Fields, segment: U32, offset: U32}

def replace(xs: W.Fields, +key: String, +v: String) -> W.Fields:
    match xs:
        case Nil{}:
            [W.Field{key, v}]
        case Con{W.Field{+k, +old}, +t}:
            Bool.pick(W.Fields, String.eq(k, key), W.Field{k, v} <> t,
                W.Field{k, old} <> replace(t, key, v))

def batch(db: State, +source: String, +body: W.Bytes) -> S.Batch:
    Db{rs, keys, _, _} = db
    S.ingest(body, W.len(body), source, W.get(keys, source), rs, 0)

def commit(b: S.Batch, db: State, +source: String) -> State:
    S.Batch{n, id, rs} = b
    Db{_, keys, part, off} = db
    +pos = (off + n + 8 + U32.from_nat(String.length(source)) : U32)
    +rotate = (pos >= 1073741824 : U32)
    Db{rs, replace(keys, source, id), (part + Bool.to_u32(rotate) : U32),
        Bool.pick(U32, rotate, 0, pos)}

def segment(db: State, +path: String) -> String:
    Db{_, _, +part, _} = db
    Bool.pick(String, U32.is_eq(part, 0), path, path ++ "." ++ U32.show(part))

def position(db: State) -> U32:
    Db{_, _, _, off} = db
    off

def used(b: S.Batch) -> U32:
    S.Batch{n, _, _} = b
    n

# The append log commits a source and its complete frame batch together.
@unsafe def reload(+path: String, +db: State) -> IO(State):
    +off = position(db)
    do IO<State>:
        +h : W.Bytes <- load(segment(db, path), off, 8)
        record(path, off, db, W.word(h), W.word(W.skip(h, 4)), W.len(h))

@unsafe def record(+path: String, +off: U32, +db: State, +k: U32, +n: U32,
    size: U32) -> IO(State):
    match size:
        case 0:
            IO.pure(State, db)
        case _:
            do IO<State>:
                +data : W.Bytes <- load(segment(db, path), (off + 8 : U32),
                    U32.min(2101248, (k + n : U32)))
                +src : String = W.text(W.take(data, k))
                +b : S.Batch = batch(db, src, W.skip(data, k))
                resume(path, off, db, b, src,
                    U32.is_eq(W.len(data), (k + n : U32)) && (n > 0 : U32) && U32.is_eq(used(b), n))

@unsafe def resume(+path: String, +off: U32, +db: State, b: S.Batch, src: String,
    ok: Bool) -> IO(State):
    match ok:
        case True{}:
            reload(path, commit(b, db, src))
        case False{}:
            do IO<State>:
                IO.try(Unit, trim_file(segment(db, path), off))
                return db

def Hub() -> Data:
    Chan(State)

def unlock(h: Hub, db: State) -> IO(Unit):
    do IO<Unit>:
        r : Result<&1, &1, State, Unit> <- Chan.send(State, h, db)
        return Unit{}

def lock(h: Hub) -> IO(State):
    do IO<State>:
        r : Maybe<&1, State> <- Chan.recv(State, h)
        return Maybe.default(&1, State, r, Db{[], [], 0, 0})

def journal(cfg: Config) -> String:
    Cfg{_, path, _, _, _, _} = cfg
    path

@unsafe def store(+h: Hub, +cfg: Config, +db: State, +b: S.Batch, +src: String, data: W.Bytes,
    ok: Bool) -> IO(U32):
    match ok:
        case False{}:
            do IO<U32>:
                unlock(h, db)
                return 0
        case True{}:
            path = segment(db, journal(cfg))
            +n = used(b)
            +key = W.bytes(src)
            record = W.pack(W.len(key), W.pack(n, W.cat(key, W.take(data, n))))
            do IO<U32>:
                save(path, "a", record)
                +next : State = commit(b, db, src)
                unlock(h, next)
                hook(cfg, db, next)
                return n

def push(+h: Hub, cfg: Config, +src: String, +data: W.Bytes, partial: Bool) -> IO(U32):
    do IO<U32>:
        +db : State <- lock(h)
        +b : S.Batch = batch(db, src, data)
        store(h, cfg, db, b, src, data, (used(b) > 0 : U32) &&
            (partial || U32.is_eq(used(b), W.len(data))))

@unsafe def packets(s: Socket, +h: Hub, +cfg: Config, +id: String) -> IO(Unit):
    do IO<Unit>:
        r : Socket & W.Recv <- TCP.recv_bytes(s, 524304)
        packet(r, h, cfg, id)

@unsafe def packet(r: Socket & W.Recv, +h: Hub, +cfg: Config, +id: String) -> IO(Unit):
    match r:
        case (s, Done{Some{b}}):
            do IO<Unit>:
                n : U32 <- push(h, cfg, id, b, False{})
                packets(s, h, cfg, id)
        case (s, _):
            Socket.close(s)

type Reply is Data:
    Response{code: U32, mime: String, extra: String, body: W.Bytes, path: String,
        offset: U32, size: U32}

def binary(code: U32, +b: W.Bytes) -> Reply:
    Response{code, "application/octet-stream", "", b, "", 0, W.len(b)}

def json(code: U32, extra: String, s: String) -> Reply:
    +b = W.bytes(s)
    Response{code, "application/json", extra, b, "", 0, W.len(b)}

def reason(code: U32) -> String:
    match code:
        case 200:
            "OK"
        case 204:
            "No Content"
        case 206:
            "Partial Content"
        case 303:
            "See Other"
        case 400:
            "Bad Request"
        case 401:
            "Unauthorized"
        case 403:
            "Forbidden"
        case 404:
            "Not Found"
        case 413:
            "Content Too Large"
        case 416:
            "Range Not Satisfiable"
        case _:
            "Internal Server Error"

def error(+code: U32) -> Reply:
    json(code, "", "{\"error\":" ++ W.quote(reason(code)) ++ "}")

def answer(r: Reply) -> IO(Reply):
    IO.pure(Reply, r)

def fail(code: U32) -> IO(Reply):
    answer(error(code))

def mime(+path: String) -> String:
    js = String.ends_with(path, ".js") || String.ends_with(path, ".mjs")
    Bool.pick(String, js, "text/javascript",
    Bool.pick(String, String.ends_with(path, ".wasm"), "application/wasm",
    Bool.pick(String, String.ends_with(path, ".json"), "application/json",
    Bool.pick(String, String.ends_with(path, ".ico"), "image/x-icon",
    Bool.pick(String, String.ends_with(path, ".css"), "text/css",
    Bool.pick(String, String.ends_with(path, ".html"), "text/html",
    Bool.pick(String, String.ends_with(path, ".svg"), "image/svg+xml",
    Bool.pick(String, String.ends_with(path, ".png"), "image/png",
        "application/octet-stream"))))))))

def ranged(path: String, +size: U32, +a: U32, +b: U32, ok: Bool) -> Reply:
    match ok:
        case False{}:
            json(416, "Content-Range: bytes */" ++ U32.show(size) ++ "\r\n", "{}")
        case True{}:
            extra = "Content-Range: bytes " ++ U32.show(a) ++ "-" ++ U32.show(b) ++
                "/" ++ U32.show(size) ++ "\r\nAccept-Ranges: bytes\r\n"
            Response{206, "application/octet-stream", extra, [], path, a, (b - a + 1 : U32)}

def file_reply(+path: String, +size: U32, +range: String, full: Bool, ui: Bool) -> Reply:
    match full:
        case True{}:
            kind = Bool.pick(String, ui, mime(path), "application/octet-stream")
            Response{200, kind, "Accept-Ranges: bytes\r\n", [], path, 0, size}
        case False{}:
            parts = W.split(String.drop(range, 6n), '-')
            +l = W.first(parts)
            +r = W.second(W.split(String.drop(range, 6n), '-'))
            +suffix = String.is_empty(l)
            +a = Bool.pick(U32, suffix, (size - U32.min(size, W.num(r, 0)) : U32),
                W.num(l, size))
            +b = Bool.pick(U32, suffix || String.is_empty(r), (size - 1 : U32),
                U32.min((size - 1 : U32), W.num(r, 0)))
            ranged(path, size, a, b, String.starts_with(range, "bytes=") &&
                String.contains(range, "-") && (a <= b : U32) && (a < size : U32) &&
                (String.is_empty(r) || Maybe.is_some(&2, U32, U32.read(r))))

def sized(p: File & Res(U32), path: String, +range: String, ui: Bool) -> IO(Reply):
    match p:
        case (f, Done{n}):
            do IO<Reply>:
                File.close(f)
                return file_reply(path, n, range, String.is_empty(range), ui)
        case (f, _):
            do IO<Reply>:
                File.close(f)
                fail(404)

def stat_file(r: Res(File), path: String, range: String, ui: Bool) -> IO(Reply):
    match r:
        case Done{f}:
            do IO<Reply>:
                p : File & Res(U32) <- File.size(f)
                sized(p, path, range, ui)
        case _:
            fail(404)

def argv(xs: Args) -> List<String>:
    match xs:
        case Nil{}:
            []
        case Con{h, t}:
            h <> argv(t)

type Action is Data:
    Download{range: String, ui: Bool}
    Launch{bin: String, args: Args}
    Upload{hook: String, hash: String}

def spawn_eval(bin: String, args: List<String>) -> IO(Reply):
    match bin:
        case SNil{}:
            fail(404)
        case SCon{c, t}:
            do IO<Reply>:
                IO.spawn(Res(Output), Process.run(SCon{c, t}, args, "", 16777216, 86400000))
                answer(json(200, "", "{\"ok\":true}"))

def perform(+path: String, a: Action) -> IO(Reply):
    match a:
        case Download{range, ui}:
            do IO<Reply>:
                r : Res(File) <- File.open(path, "r")
                stat_file(r, path, range, ui)
        case Launch{bin, Con{tel, extra}}:
            args = {tel <> ("--load_model_path=" ++ path) <> argv(extra) : List<String>}
            do IO<Reply>:
                exe : String <- real(bin, 1)
                spawn_eval(exe, args)
        case Upload{hook, hash}:
            do IO<Reply>:
                IO.spawn(Res(Output), Process.run(hook, [path, hash], "", 1048576, 3600000))
                answer(binary(204, []))
        case _:
            fail(400)

def checked(path: String, action: Action, missing: Bool, inside: Bool) -> IO(Reply):
    match missing inside:
        case True{} _:
            fail(404)
        case _ False{}:
            fail(403)
        case _ _:
            perform(path, action)

def resolve(+root: String, rel: String, a: Action, safe: Bool) -> IO(Reply):
    match safe:
        case False{}:
            fail(403)
        case True{}:
            do IO<Reply>:
                +base : String <- real(root, 0)
                +path : String <- real(root ++ "/" ++ rel, 1)
                checked(path, a, String.is_empty(path), Sec.is_contained_root(base, path))

def sandbox(+root: String, +path: String, a: Action) -> IO(Reply):
    +prefix = root ++ "/"
    +rel = Bool.pick(String, String.starts_with(path, prefix),
        String.drop(path, String.length(prefix)), path)
    resolve(root, rel, a, Bool.not(String.is_empty(root)) && Sec.is_safe_rel_path(rel))

def checkpoints(r: S.Run) -> List<&2, S.Checkpoint>:
    S.Run{_, _, _, _, _, _, _, _, _, cs, _} = r
    cs

def new_files(cs: List<&2, S.Checkpoint>, +root: String, +cmd: String, +hash: String) -> IO(Unit):
    match cs:
        case Nil{}:
            IO.pure(Unit, Unit{})
        case Con{S.Ck{path, _}, t}:
            do IO<Unit>:
                r : Reply <- sandbox(root, path, Upload{cmd, hash})
                new_files(t, root, cmd, hash)

def uploads(rs: S.Runs, +old: S.Runs, +root: String, +cmd: String) -> IO(Unit):
    match rs:
        case Nil{}:
            IO.pure(Unit, Unit{})
        case Con{+r, t}:
            +hash = S.hash(r)
            count = List.length(&2, S.Checkpoint, checkpoints(S.find(old, hash)))
            cs = List.drop(&2, S.Checkpoint, checkpoints(r), count)
            do IO<Unit>:
                new_files(cs, root, cmd, hash)
                uploads(t, old, root, cmd)

def hook(cfg: Config, before: State, after: State) -> IO(Unit):
    match cfg before after:
        case Cfg{_, _, _, _, root, SCon{c, t}} Db{old, _, _, _} Db{rs, _, _, _}:
            IO.spawn(Unit, uploads(rs, old, root, SCon{c, t}))
        case _ _ _:
            IO.pure(Unit, Unit{})

def entries(cs: List<&2, S.Checkpoint>) -> Args:
    match cs:
        case Nil{}:
            []
        case Con{S.Ck{_, j}, t}:
            j <> entries(t)

def by_id(m: Maybe<&2, S.Checkpoint>, root: String, a: Action) -> IO(Reply):
    match m:
        case None{}:
            fail(404)
        case Some{S.Ck{p, _}}:
            sandbox(root, p, a)

def request_ck(r: S.Run, id: Maybe<&2, U32>, root: String, a: Action) -> IO(Reply):
    match id:
        case None{}:
            fail(400)
        case Some{i}:
            by_id(List.get(&2, S.Checkpoint, checkpoints(r), U32.to_nat(i)), root, a)

def evaluate(r: S.Run, root: String, a: Action, allowed: Bool, id: W.Json,
    path: W.Json) -> IO(Reply):
    match allowed id path:
        case _ W.Bad{} W.Bad{}:
            fail(400)
        case False{} _ _:
            fail(403)
        case _ W.Num{s} W.Bad{}:
            request_ck(r, U32.read(s), root, a)
        case _ W.Bad{} W.Str{SNil{}}:
            fail(400)
        case _ W.Bad{} W.Str{p}:
            sandbox(root, p, a)
        case _ _ _:
            fail(400)

def valid_extra(xs: Args) -> Bool:
    match xs:
        case Nil{}:
            True{}
        case Con{+v, t}:
            Bool.not(Sec.has_nul(v) || String.contains(v, "load_model_path") ||
                String.contains(v, "telemetry")) && valid_extra(t)

def launch(+j: W.Json, rs: S.Runs, +args: Args, root: String) -> IO(Reply):
    +bin = W.str(W.field(j, "bin"))
    allow = String.split(W.opt(args, "--eval-allow", ""), ',')
    tel = "--base.telemetry=unix:" ++ W.opt(args, "--socket", "/tmp/puffer_tel.sock")
    +extra = W.strings(W.list(W.field(j, "extra_args")))
    r = S.find(rs, W.str(W.field(j, "run")))
    evaluate(r, root, Launch{bin, tel <> extra},
        Sec.is_allowed_bin(allow, bin) && valid_extra(extra),
        W.field(j, "ckpt_id"), W.field(j, "ckpt_path"))

def latest(r: S.Run) -> Reply:
    S.Run{_, _, _, _, _, _, _, _, _, _, +b} = r
    binary(Bool.pick(U32, List.is_empty(&2, U32, b), 204, 200), b)

def boxes(xs: W.Fields) -> Args:
    match xs:
        case Nil{}:
            []
        case Con{W.Field{k, v}, t}:
            ("{\"name\":" ++ W.quote(W.first(W.split(k, '|'))) ++
                ",\"run\":" ++ W.quote(v) ++ "}") <> boxes(t)

type Route is Data:
    Runs{}
    Boxes{}
    BoxesAdd{}
    BoxesRemove{}
    ViewSpec{}
    Report{}
    Experiments{}
    Series{}
    RunSeries{}
    Latest{}
    Checkpoints{}
    Fetch{}
    Eval{}
    Me{}
    Push{}
    Logout{}
    Link{}
    Login{}
    Unknown{}

def route_id(+s: String) -> Route:
    Bool.pick(Route, String.eq(s, "GET /api/runs"), Runs{},
    Bool.pick(Route, String.eq(s, "GET /api/boxes"), Boxes{},
    Bool.pick(Route, String.eq(s, "POST /api/boxes/add"), BoxesAdd{},
    Bool.pick(Route, String.eq(s, "POST /api/boxes/remove"), BoxesRemove{},
    Bool.pick(Route, String.eq(s, "GET /api/view"), ViewSpec{},
    Bool.pick(Route, String.eq(s, "GET /api/report"), Report{},
    Bool.pick(Route, String.eq(s, "GET /api/experiments"), Experiments{},
    Bool.pick(Route, String.eq(s, "GET /api/series"), Series{},
    Bool.pick(Route, String.eq(s, "GET /api/run_series"), RunSeries{},
    Bool.pick(Route, String.eq(s, "GET /api/eval/latest"), Latest{},
    Bool.pick(Route, String.eq(s, "GET /api/checkpoints"), Checkpoints{},
    Bool.pick(Route, String.eq(s, "GET /api/checkpoints/download"), Fetch{},
    Bool.pick(Route, String.eq(s, "POST /api/eval/start"), Eval{},
    Bool.pick(Route, String.eq(s, "GET /api/me"), Me{},
    Bool.pick(Route, String.eq(s, "POST /ingest/puf1"), Push{},
    Bool.pick(Route, String.eq(s, "POST /auth/logout"), Logout{},
    Bool.pick(Route, String.eq(s, "GET /auth/login"), Link{},
    Bool.pick(Route, String.eq(s, "POST /auth/login"), Login{},
        Unknown{}))))))))))))))))))

def box_row_fields(+name: String, q: String & String) -> String:
    (uri, key) = q
    Bool.pick(String, String.is_empty(name) || String.starts_with(name, "#"), "",
        "{\"name\":" ++ W.quote(name) ++ ",\"uri\":" ++ W.quote(uri) ++
        ",\"key\":" ++ W.quote(String.trim(key)) ++ "}")

def box_row_pair(p: String & String) -> String:
    (name, rest) = p
    box_row_fields(name, W.split(String.trim(rest), ' '))

def box_row(+line: String) -> String:
    box_row_pair(W.split(String.trim(line), ' '))

def box_rows(xs: Args) -> List<&2, String>:
    match xs:
        case Nil{}:
            []
        case Con{h, +t}:
            +r = box_row(h)
            Bool.pick(List<&2, String>, String.is_empty(r), box_rows(t), r <> box_rows(t))

def list_boxes(keys: W.Fields) -> IO(Reply):
    do IO<Reply>:
        home : String <- env("HOME", ".")
        data : W.Bytes <- load(home ++ "/.config/puffertel/boxes.conf", 0, 65536)
        answer(json(200, "", "{\"boxes\":[" ++
            String.join(box_rows(String.lines(W.text(data))), ",") ++
            "],\"streams\":[" ++ String.join(boxes(keys), ",") ++ "]}"))

def box_cli_reply(r: Res(Output)) -> IO(Reply):
    match r:
        case Done{(0, _)}:
            answer(json(200, "", "{\"ok\":true}"))
        case _:
            fail(400)

def add_box_api(body: W.Bytes) -> IO(Reply):
    +obj = W.json(W.text(body))
    +name = String.trim(W.str(W.field(obj, "name")))
    +host = String.trim(W.str(W.field(obj, "host")))
    +port = String.trim(W.str(W.field(obj, "port")))
    +puf = String.trim(W.str(W.field(obj, "puf_dir")))
    +key = String.trim(W.str(W.field(obj, "key")))
    +base_args = {["add-box", name, host, port, puf] : Args}
    full = Bool.pick(Args, String.is_empty(key), base_args,
        List.append(&2, String, base_args, [key]))
    do IO<Reply>:
        home : String <- env("HOME", ".")
        r : Res(Output) <- Process.run(home ++ "/.local/bin/puffertel", argv(full), "", 4096, 15000)
        box_cli_reply(r)

def load_or(b: W.Bytes, next: IO(W.Bytes)) -> IO(W.Bytes):
    match b:
        case Nil{}:
            next
        case Con{c, t}:
            IO.pure(W.Bytes, c <> t)

def load_first(paths: Args) -> IO(W.Bytes):
    match paths:
        case Nil{}:
            IO.pure(W.Bytes, [])
        case Con{p, t}:
            do IO<W.Bytes>:
                b : W.Bytes <- load(p, 0, 262144)
                load_or(b, load_first(t))

def safe_key(+s: String) -> Bool:
    Bool.not(String.is_empty(s)) && Sec.is_safe_rel_path(s) && Bool.not(String.contains(s, "/"))

def opt_path(ok: Bool, p: String, +tail: Args) -> Args:
    Bool.pick(Args, ok, p <> tail, tail)

def serve_json_or_empty(b: W.Bytes) -> IO(Reply):
    match b:
        case Nil{}:
            answer(json(200, "", "{}"))
        case Con{c, t}:
            answer(json(200, "", W.text(c <> t)))

def serve_report(b: W.Bytes) -> IO(Reply):
    match b:
        case Nil{}:
            answer(json(200, "", "{\"text\":\"\"}"))
        case Con{c, t}:
            answer(json(200, "", "{\"text\":" ++ W.quote(W.text(c <> t)) ++ "}"))

def get_view_spec(+q: W.Fields) -> IO(Reply):
    +run_id = W.get(q, "run")
    +run_hash = W.get(q, "hash")
    +env_name = W.get(q, "env")
    do IO<Reply>:
        +home : String <- env("HOME", ".")
        +base : String = home ++ "/.config/puffertel/views"
        p4 : Args = [base ++ "/global.json"]
        p3 : Args = opt_path(safe_key(env_name), base ++ "/envs/" ++ env_name ++ ".json", p4)
        p2 : Args = opt_path(safe_key(run_hash), base ++ "/runs/" ++ run_hash ++ ".json", p3)
        p1 : Args = opt_path(safe_key(run_id), base ++ "/runs/" ++ run_id ++ ".json", p2)
        b : W.Bytes <- load_first(p1)
        serve_json_or_empty(b)

def get_report(+q: W.Fields) -> IO(Reply):
    +run_id = W.get(q, "run")
    +run_hash = W.get(q, "hash")
    do IO<Reply>:
        +home : String <- env("HOME", ".")
        +base : String = home ++ "/.local/share/puffertel/data/reports"
        p4 : Args = opt_path(safe_key(run_hash), base ++ "/" ++ run_hash ++ ".md", [])
        p3 : Args = opt_path(safe_key(run_id), base ++ "/" ++ run_id ++ ".md", p4)
        p2 : Args = opt_path(safe_key(run_hash), base ++ "/" ++ run_hash ++ ".json", p3)
        p1 : Args = opt_path(safe_key(run_id), base ++ "/" ++ run_id ++ ".json", p2)
        b : W.Bytes <- load_first(p1)
        serve_report(b)

def get_experiments() -> IO(Reply):
    do IO<Reply>:
        home : String <- env("HOME", ".")
        b : W.Bytes <- load(home ++ "/.local/share/puffertel/data/experiments.json", 0, 262144)
        serve_json_or_empty(b)

def remove_box_api(body: W.Bytes) -> IO(Reply):
    +name = String.trim(W.str(W.field(W.json(W.text(body)), "name")))
    do IO<Reply>:
        home : String <- env("HOME", ".")
        r : Res(Output) <- Process.run(home ++ "/.local/bin/puffertel",
            ["remove-box", name], "", 4096, 15000)
        box_cli_reply(r)

@unsafe def api(db: State, cfg: Config, +q: W.Fields, range: String, body: W.Bytes,
    +route: Route) -> IO(Reply):
    Db{+rs, keys, _, _} = db
    Cfg{args, _, _, _, +root, _} = cfg
    +r = S.find(rs, W.get(q, "run"))
    serve_api(rs, keys, r, q, range, body, root, args, route)

def serve_api(rs: S.Runs, keys: W.Fields, +r: S.Run, +q: W.Fields, range: String,
    body: W.Bytes, root: String, args: Args, route: Route) -> IO(Reply):
    match route:
        case Runs{}:
            s = String.join(S.descriptions(rs), ",")
            answer(json(200, "", "{\"runs\":[" ++ s ++ "]}"))
        case Boxes{}:
            list_boxes(keys)
        case BoxesAdd{}:
            add_box_api(body)
        case BoxesRemove{}:
            remove_box_api(body)
        case ViewSpec{}:
            get_view_spec(q)
        case Report{}:
            get_report(q)
        case Experiments{}:
            get_experiments()
        case Series{}:
            answer(binary(200, S.series(rs, q)))
        case RunSeries{}:
            answer(binary(200, S.run_series(rs, q)))
        case Latest{}:
            answer(latest(r))
        case Checkpoints{}:
            s = String.join(entries(checkpoints(r)), ",")
            answer(Bool.pick(Reply, String.is_empty(S.hash(r)), error(404),
                json(200, "", "{\"checkpoints\":[" ++ s ++ "]}")))
        case Fetch{}:
            request_ck(r, U32.read(W.get(q, "id")), root, Download{range, False{}})
        case Eval{}:
            launch(W.json(W.text(body)), rs, args, root)
        case _:
            fail(404)

def cookie(xs: W.Fields, +read: String, +admin: String) -> Sec.Role:
    match xs:
        case Nil{}:
            Sec.RoleNone{}
        case Con{W.Field{k, v}, t}:
            +tok = W.get(W.params(String.split(v, ';')), "puf_session")
            +role = Sec.classify_role(read, admin, tok)
            Bool.pick(Sec.Role, String.eq(k, "cookie") && Sec.authorize(role, Sec.ActRead{}),
                role, cookie(t, read, admin))

def role_name(role: Sec.Role) -> String:
    match role:
        case Sec.RoleAdmin{}:
            "admin"
        case _:
            "read"

def session(tok: String, share: Bool) -> String:
    "Set-Cookie: puf_session=" ++ tok ++ "; HttpOnly; SameSite=Lax; Path=/" ++
        Bool.pick(String, share, "; Secure", "") ++ "\r\n"

def login(tok: String, role: Sec.Role, share: Bool, redirect: Bool) -> IO(Reply):
    match role redirect:
        case Sec.RoleNone{} _:
            fail(401)
        case _ True{}:
            answer(json(303, session(tok, share) ++ "Location: /\r\n", "{}"))
        case r _:
            answer(json(200, session(tok, share), "{\"role\":\"" ++ role_name(r) ++ "\"}"))

@unsafe def authorized(+h: Hub, cfg: Config, +q: W.Fields, range: String, body: W.Bytes,
    role: Sec.Role, local: Bool, allowed: Bool, route: Route) -> IO(Reply):
    match role allowed route:
        case Sec.RoleNone{} _ _:
            fail(401)
        case _ False{} _:
            fail(403)
        case r _ Me{}:
            required = Bool.pick(String, local, "false", "true")
            answer(json(200, "", "{\"role\":\"" ++ role_name(r) ++
                "\",\"auth_required\":" ++ required ++ "}"))
        case _ _ Push{}:
            box = W.fallback(W.get(q, "box"), "push")
            +stream = W.get(q, "stream")
            +src = box ++ Bool.pick(String, String.is_empty(stream), "", "|" ++ stream)
            receive(h, cfg, src, body, (String.length(src) <= 1024n : Nat))
        case _ _ path:
            do IO<Reply>:
                +db : State <- lock(h)
                unlock(h, db)
                api(db, cfg, q, range, body, path)

def receive(h: Hub, cfg: Config, src: String, body: W.Bytes, valid: Bool) -> IO(Reply):
    match valid:
        case False{}:
            fail(400)
        case True{}:
            do IO<Reply>:
                n : U32 <- push(h, cfg, src, body, False{})
                answer(Bool.pick(Reply, U32.is_eq(n, 0), error(400),
                    json(200, "", "{\"ok\":true}")))

def policy(+args: Args, +headers: W.Fields, loop: Bool) -> Bool:
    proxy = W.has(headers, "x-forwarded-host") || W.has(headers, "x-forwarded-proto") ||
        W.has(headers, "x-forwarded-for") || W.has(headers, "cf-connecting-ip") ||
        W.has(headers, "forwarded") || W.has(headers, "x-real-ip")
    enabled = flag(args, "--local-no-auth") || String.eq(W.opt(args, "--host", "127.0.0.1"),
        "127.0.0.1")
    Sec.local_admin(loop, enabled, proxy, flag(args, "--share") || flag(args, "--require-auth"))

@unsafe def dispatch(h: Hub, +cfg: Config, +headers: W.Fields, +q: W.Fields, +body: W.Bytes,
    loop: Bool, +route: Route, +path: String, static: Bool) -> IO(Reply):
    Cfg{+args, _, +admin, +read, _, _} = cfg
    +auth = W.get(headers, "authorization")
    +local = policy(args, headers, loop)
    given = Bool.pick(Sec.Role, String.starts_with(String.to_lower(auth), "bearer "),
        Sec.classify_role(read, admin, String.trim(String.drop(auth, 7n))),
        cookie(headers, read, admin))
    +role = Bool.pick(Sec.Role, local, Sec.RoleAdmin{}, given)
    needs = String.eq(path, "/api/eval/start") || String.eq(path, "/ingest/puf1") ||
        String.eq(path, "/api/boxes/add") || String.eq(path, "/api/boxes/remove")
    allowed = Sec.authorize(role, Bool.pick(Sec.Action, needs, Sec.ActAdmin{}, Sec.ActRead{}))
    routes(h, cfg, q, W.get(headers, "range"), body, role, local, allowed, path,
        args, read, admin, static, route)

def routes(h: Hub, cfg: Config, q: W.Fields, range: String, body: W.Bytes,
    role: Sec.Role, local: Bool, allowed: Bool, +path: String, +args: Args,
    read: String, admin: String, static: Bool, route: Route) -> IO(Reply):
    match static route:
        case True{} _:
            rel = Bool.pick(String, String.eq(path, "/"), "index.html", String.drop(path, 1n))
            sandbox(W.opt(args, "--ui-dir", "./ui"), rel, Download{range, True{}})
        case _ Logout{}:
            answer(json(200, session("; Max-Age=0", flag(args, "--share")), "{}"))
        case _ Link{}:
            +tok = W.get(q, "token")
            login(tok, Sec.classify_role(read, admin, tok), flag(args, "--share"), True{})
        case _ Login{}:
            +tok = W.str(W.field(W.json(W.text(body)), "token"))
            login(tok, Sec.classify_role(read, admin, tok), flag(args, "--share"), False{})
        case _ r:
            authorized(h, cfg, q, range, body, role, local, allowed, r)

@unsafe def stream(s: Socket, +path: String, +offset: U32, +n: U32) -> IO(Unit):
    match n:
        case 0:
            Socket.close(s)
        case _:
            do IO<Unit>:
                +data : W.Bytes <- load(path, offset, U32.min(n, 65536))
                p : Socket & W.Send <- TCP.send_bytes(s, data)
                streamed(p, path, offset, n, W.len(data))

@unsafe def streamed(p: Socket & W.Send, path: String, offset: U32, n: U32, +m: U32) -> IO(Unit):
    match p m:
        case (s, _) 0:
            Socket.close(s)
        case (s, Fail{_}) _:
            Socket.close(s)
        case (s, _) +k:
            stream(s, path, (offset + k : U32), (n - k : U32))

def respond(s: Socket, r: Reply, +head: Bool) -> IO(Unit):
    Response{+code, mime, extra, body, +path, off, +n} = r
    hdr = "HTTP/1.1 " ++ U32.show(code) ++ " " ++ reason(code) ++
        "\r\nConnection: close\r\nCache-Control: no-cache\r\nContent-Type: " ++ mime ++
        "\r\nContent-Length: " ++ U32.show(n) ++ "\r\n" ++ extra ++ "\r\n"
    do IO<Unit>:
        t : Socket <- W.send(s, W.cat(W.bytes(hdr), Bool.pick(W.Bytes, head, [], body)))
        stream(t, path, off, Bool.pick(U32, head || String.is_empty(path), 0, n))

type Request is Data:
    Req{method: String, target: String, headers: W.Fields}

@unsafe def parse(lines: Args) -> Request:
    match lines:
        case Con{line, tail}:
            parts(String.split(line, ' '), W.headers(tail))
        case _:
            Req{"", "", []}

def parts(words: Args, hs: W.Fields) -> Request:
    match words:
        case Con{m, Con{t, _}}:
            Req{m, t, hs}
        case _:
            Req{"", "", []}

def handle(s: Socket, h: Hub, cfg: Config, loop: Bool, req: Request, body: W.Bytes) -> IO(Unit):
    Req{+m, +target, hs} = req
    +path = W.decode(W.first(W.split(target, '?')))
    query = W.params(String.split(W.second(W.split(target, '?')), '&'))
    +head = String.eq(m, "HEAD")
    ui = (head || String.eq(m, "GET")) &&
        (String.eq(path, "/") || String.starts_with(path, "/assets/"))
    do IO<Unit>:
        r : Reply <- dispatch(h, cfg, hs, query, body, loop, route_id(m ++ " " ++ path), path, ui)
        respond(s, r, head)

@unsafe def payload(s: Socket, h: Hub, cfg: Config, loop: Bool, req: Request, b: W.Bytes,
    +left: U32, bad: Bool) -> IO(Unit):
    match left bad:
        case _ True{}:
            respond(s, error(400), False{})
        case 0 _:
            handle(s, h, cfg, loop, req, List.reverse(&2, U32, b))
        case +n _:
            do IO<Unit>:
                p : Socket & W.Bytes <- W.read(s, U32.min(n, 65536))
                extend(p, h, cfg, loop, req, b, n)

@unsafe def extend(p: Socket & W.Bytes, h: Hub, cfg: Config, loop: Bool, req: Request,
    b: W.Bytes, left: U32) -> IO(Unit):
    (s, +data) = p
    payload(s, h, cfg, loop, req, W.cat(List.reverse(&2, U32, data), b),
        (left - W.len(data) : U32), List.is_empty(&2, U32, data))

def start_body(s: Socket, h: Hub, cfg: Config, loop: Bool, +req: Request, +b: W.Bytes) -> IO(Unit):
    Req{_, _, +hs} = req
    +n = W.num(W.fallback(W.get(hs, "content-length"), "0"), 4294967295)
    bad = (n > 2097152 : U32) || (W.len(b) > n : U32) || W.has(hs, "transfer-encoding")
    payload(s, h, cfg, loop, req, List.reverse(&2, U32, b), (n - W.len(b) : U32), bad)

@unsafe def request(s: Socket, h: Hub, cfg: Config, loop: Bool, +b: W.Bytes, end: U32) -> IO(Unit):
    match end:
        case 0:
            do IO<Unit>:
                p : Socket & W.Bytes <- W.read(s, 16384)
                more(p, h, cfg, loop, b)
        case +n:
            req = parse(String.lines(W.text(W.take(b, n))))
            start_body(s, h, cfg, loop, req, W.skip(b, n))

@unsafe def more(p: Socket & W.Bytes, h: Hub, cfg: Config, loop: Bool, b: W.Bytes) -> IO(Unit):
    match p:
        case (s, Nil{}):
            Socket.close(s)
        case (s, data):
            +all = W.cat(b, data)
            limited(s, h, cfg, loop, all, (W.len(all) > 131072 : U32))

@unsafe def limited(s: Socket, h: Hub, cfg: Config, loop: Bool, +b: W.Bytes,
    over: Bool) -> IO(Unit):
    match over:
        case True{}:
            respond(s, error(413), False{})
        case False{}:
            request(s, h, cfg, loop, b, W.boundary(b, 0))

def client(p: Socket & U32, h: Hub, cfg: Config) -> IO(Unit):
    (s, local) = p
    request(s, h, cfg, U32.is_eq(local, 1), [], 0)

def connection(s: Socket, h: Hub, cfg: Config, id: U32, http: Bool) -> IO(Unit):
    match http:
        case True{}:
            do IO<Unit>:
                p : Socket & U32 <- peer(s)
                client(p, h, cfg)
        case False{}:
            packets(s, h, cfg, "unix-" ++ U32.show(id))

@unsafe def listen(l: Listener, h: Hub, cfg: Config, id: U32, http: Bool) -> IO(Unit):
    do IO<Unit>:
        p : Listener & Res(Socket) <- TCP.accept(l)
        accepted(p, h, cfg, id, http)

@unsafe def accepted(p: Listener & Res(Socket), +h: Hub, +cfg: Config, +id: U32,
    +http: Bool) -> IO(Unit):
    match p:
        case (l, Done{s}):
            do IO<Unit>:
                IO.spawn(Unit, connection(s, h, cfg, id, http))
                listen(l, h, cfg, (id + 1 : U32), http)
        case (l, Fail{_}):
            do IO<Unit>:
                IO.sleep(100)
                listen(l, h, cfg, id, http)

def offset(xs: W.Fields, +path: String) -> U32:
    W.num(W.get(xs, path), 0)

def offsets(xs: W.Fields) -> String:
    match xs:
        case Nil{}:
            ""
        case Con{W.Field{SNil{}, _}, t}:
            offsets(t)
        case Con{W.Field{k, v}, t}:
            W.encode(k) ++ "=" ++ v ++ "\n" ++ offsets(t)

def persist(+base: String, pos: W.Fields, changed: Bool) -> IO(Unit):
    match changed:
        case False{}:
            IO.pure(Unit, Unit{})
        case True{}:
            +tmp = base ++ ".new"
            do IO<Unit>:
                save(tmp, "w", W.bytes(offsets(pos)))
                out : String <- command("/usr/bin/mv", ["-f", "--", tmp, base])
                return Unit{}

def scan(xs: Args, +h: Hub, +cfg: Config, +pos: W.Fields) -> IO(W.Fields):
    match xs:
        case Nil{}:
            IO.pure(W.Fields, pos)
        case Con{SNil{}, t}:
            scan(t, h, cfg, pos)
        case Con{+path, t}:
            +off = offset(pos, path)
            do IO<W.Fields>:
                data : W.Bytes <- load(path, off, 1048576)
                +n : U32 <- push(h, cfg, path, data, True{})
                +next : W.Fields = replace(pos, path, U32.show((off + n : U32)))
                persist(journal(cfg) ++ ".offsets", next, U32.is_ne(n, 0))
                scan(t, h, cfg, next)

@unsafe def offline(+dir: String, +h: Hub, +cfg: Config, pos: W.Fields) -> IO(Unit):
    do IO<Unit>:
        s : String <- command("/usr/bin/find", [dir, "-type", "f", "-name", "*.puf"])
        next : W.Fields <- scan(String.lines(s), h, cfg, pos)
        IO.sleep(1500)
        offline(dir, h, cfg, next)

def files(dir: String, h: Hub, +cfg: Config) -> IO(Unit):
    match dir:
        case SNil{}:
            IO.pure(Unit, Unit{})
        case SCon{c, t}:
            do IO<Unit>:
                b : W.Bytes <- load(journal(cfg) ++ ".offsets", 0, 1048576)
                offline(SCon{c, t}, h, cfg, W.params(String.lines(W.text(b))))

def local_listener(+path: String, h: Hub, cfg: Config) -> IO(Unit):
    match path:
        case SNil{}:
            IO.pure(Unit, Unit{})
        case SCon{c, t}:
            do IO<Unit>:
                l : Listener <- IO.try(Listener, unix(SCon{c, t}))
                listen(l, h, cfg, 1, False{})

def start(+args: Args, +settings: W.Fields) -> IO(Unit):
    +host = W.opt(args, "--host", "127.0.0.1")
    +port = W.num(W.opt(args, "--port", W.get(settings, "port")), 8420)
    +dir = W.opt(args, "--data-dir", W.fallback(W.get(settings, "data"), "./data"))
    +path = dir ++ "/frames.log"
    root = W.opt(args, "--checkpoint-dir", W.get(settings, "checkpoints"))
    do IO<Unit>:
        admin : String <- env("PUF_ADMIN_TOKEN",
            W.opt(args, "--admin-token", W.get(settings, "token")))
        read : String <- env("PUF_READ_TOKEN",
            W.opt(args, "--read-token", W.get(settings, "read")))
        hook : String <- env("PUF_R2_CMD", W.opt(args, "--r2-cmd", ""))
        +cfg : Config = Cfg{args, path, admin, read, root, hook}
        ignored : String <- command("/usr/bin/mkdir", ["-p", "--", dir])
        l : Listener <- IO.try(Listener, TCP.listen(host, port))
        db : State <- reload(path, Db{[], [], 0, 0})
        +h : Hub <- Chan.new(State, 1)
        unlock(h, db)
        IO.spawn(Unit, local_listener(W.opt(args, "--socket", "/tmp/puffer_tel.sock"), h, cfg))
        IO.spawn(Unit, files(W.opt(args, "--puf-dir", ""), h, cfg))
        IO.print("PufferTel http://" ++ host ++ ":" ++ U32.show(port))
        listen(l, h, cfg, 0, True{})

def token() -> IO(String):
    do IO<String>:
        a : U32 <- IO.try(U32, IO.random_u32())
        b : U32 <- IO.try(U32, IO.random_u32())
        c : U32 <- IO.try(U32, IO.random_u32())
        d : U32 <- IO.try(U32, IO.random_u32())
        return W.hex(W.pack(a, W.pack(b, W.pack(c, W.pack(d, [])))))

def configure(+home: String, +path: String, data: W.Bytes) -> IO(W.Fields):
    match data:
        case Nil{}:
            +base = home ++ "/.local/share/puffertel"
            do IO<W.Fields>:
                admin : String <- token()
                read : String <- token()
                +s : String = "port=8420\ntoken=" ++ admin ++ "\nread=" ++ read ++
                    "\ndata=" ++ base ++ "/data\npuf=" ++ base ++ "/puf\ncheckpoints=" ++
                    base ++ "/checkpoints\n"
                out : String <- command("/usr/bin/mkdir", ["-p", "-m", "700", "--",
                    home ++ "/.config/puffertel"])
                save(path, "x", W.bytes(s))
                return W.params(String.lines(s))
        case Con{c, t}:
            IO.pure(W.Fields, W.params(String.lines(W.text(c <> t))))

# One worker per box. SSH only runs find and dd on the remote machine.
type Agent is Data:
    Agent{url: String, token: String, box: String, dir: String, ssh: Args, base: String}

def safe_remote(s: String) -> Bool:
    match s:
        case SNil{}:
            True{}
        case SCon{+c, t}:
            (Char.is_alpha(c) || Char.is_digit(c) || String.contains("/._-", SCon{c, ""})) &&
                safe_remote(t)

def listing(dir: String, ssh: Args) -> IO(String):
    match ssh:
        case Nil{}:
            command("/usr/bin/find", [dir, "-type", "f", "-name", "*.puf", "-printf", "%s\t%p\n"])
        case Con{h, t}:
            cmd = "find " ++ dir ++ " -type f -name '*.puf' -printf '%s\\t%p\\n'"
            command("ssh", h <> argv(List.append(&2, String, t, [cmd])))

def fetch(+path: String, off: U32, +tmp: String, ssh: Args, safe: Bool) -> IO(W.Bytes):
    match ssh safe:
        case Nil{} _:
            load(path, off, 1048576)
        case _ False{}:
            IO.pure(W.Bytes, [])
        case Con{h, t} _:
            cmd = "dd if=" ++ path ++ " iflag=skip_bytes,count_bytes bs=65536 skip=" ++
                U32.show(off) ++ " count=1048576 status=none"
            remote = argv(List.append(&2, String, t, [cmd]))
            do IO<W.Bytes>:
                out : String <- command("/bin/sh",
                    "-c" <> "exec ssh \"$@\" > \"$0\"" <> tmp <> h <> remote)
                load(tmp, 0, 1048576)

def posted(r: Res(Output), n: U32) -> IO(U32):
    match r:
        case Done{(0, _)}:
            IO.pure(U32, n)
        case _:
            do IO<U32>:
                IO.print_err("PufferTel upload failed, retaining offset")
                return 0

def post(url: String, token: String, +tmp: String, data: W.Bytes, n: U32) -> IO(U32):
    match n:
        case 0:
            IO.pure(U32, 0)
        case +size:
            do IO<U32>:
                save(tmp, "w", W.take(data, size))
                r : Res(Output) <- Process.run("curl", ["-fsS", "--max-time", "25", "-H", "@-",
                    "-H", "Expect:", "-H", "Content-Type: application/octet-stream",
                    "--data-binary", "@" ++ tmp, url], "Authorization: Bearer " ++ token ++ "\n",
                    65536, 30000)
                posted(r, size)

def transfer_from(a: Agent, +path: String, off: U32) -> IO(U32):
    Agent{url, token, box, _, ssh, base} = a
    +tmp = base ++ ".part"
    target = url ++ "/ingest/puf1?box=" ++ W.encode(box) ++ "&stream=" ++ W.encode(path)
    do IO<U32>:
        +b : W.Bytes <- fetch(path, off, tmp, ssh, safe_remote(path))
        +u : U32 = used(S.ingest(b, W.len(b), "", "continued", [], 0))
        post(target, token, tmp, b, u)

def transfer_retry(+a: Agent, +path: String, +off: U32, +u: U32, +blen: U32,
    +target: String, +token: String, +tmp: String, b: W.Bytes, retry: Bool) -> IO(U32):
    match retry:
        case True{}:
            # File was truncated and rewritten past the old offset (e.g. restarted same run_id).
            transfer_from(a, path, 0)
        case False{}:
            do IO<U32>:
                n : U32 <- post(target, token, tmp, b, u)
                return (off + n : U32)

def transfer(+a: Agent, +path: String, +off: U32) -> IO(U32):
    Agent{url, token, box, _, ssh, base} = a
    +tmp = base ++ ".part"
    +target = url ++ "/ingest/puf1?box=" ++ W.encode(box) ++ "&stream=" ++ W.encode(path)
    do IO<U32>:
        +b : W.Bytes <- fetch(path, off, tmp, ssh, safe_remote(path))
        +blen : U32 = W.len(b)
        +u : U32 = used(S.ingest(b, blen, "", "continued", [], 0))
        transfer_retry(a, path, off, u, blen, target, token, tmp, b,
            U32.is_eq(u, 0) && (off > 0 : U32) && (blen > 0 : U32))

def sync_one(a: Agent, +path: String, +size: U32, +off: U32, same: Bool, shrunk: Bool) -> IO(U32):
    match same shrunk:
        case True{} _:
            IO.pure(U32, off)
        case _ True{}:
            transfer_from(a, path, 0)
        case _ _:
            transfer(a, path, off)

def sync_path(+path: String, sz_s: String, +a: Agent, +pos: W.Fields, +base: String,
    empty: Bool) -> IO(W.Fields):
    match empty:
        case True{}:
            IO.pure(W.Fields, pos)
        case False{}:
            +off = offset(pos, path)
            +size = W.num(sz_s, 0)
            do IO<W.Fields>:
                +new_off : U32 <- sync_one(a, path, size, off,
                    U32.is_eq(size, off), (size < off : U32))
                +next : W.Fields = replace(pos, path, U32.show(new_off))
                persist(base, next, U32.is_ne(new_off, off))
                return next

def sync_item(p: String & String, +a: Agent, +pos: W.Fields, +base: String) -> IO(W.Fields):
    (sz_s, +path) = p
    sync_path(path, sz_s, a, pos, base, String.is_empty(path))

def sync(xs: Args, +a: Agent, +pos: W.Fields, +base: String) -> IO(W.Fields):
    match xs:
        case Nil{}:
            IO.pure(W.Fields, pos)
        case Con{SNil{}, t}:
            sync(t, a, pos, base)
        case Con{+entry, t}:
            do IO<W.Fields>:
                next : W.Fields <- sync_item(W.split(entry, '\t'), a, pos, base)
                sync(t, a, next, base)

@unsafe def follow(+a: Agent, pos: W.Fields) -> IO(Unit):
    Agent{_, _, _, dir, ssh, base} = a
    do IO<Unit>:
        s : String <- listing(dir, ssh)
        next : W.Fields <- sync(String.lines(s), a, pos, base)
        IO.sleep(2000)
        follow(a, next)

def worker(+args: Args, +settings: W.Fields, url: String, +box: String, ok: Bool) -> IO(Unit):
    match ok:
        case False{}:
            IO.die(Unit, 1, "Invalid box or remote path")
        case True{}:
            +host = W.opt(args, "--ssh", "")
            port = W.opt(args, "--ssh-port", "22")
            +key = W.opt(args, "--ssh-key", "")
            +target = {["-p", port, host] : Args}
            opts = Bool.pick(Args, String.is_empty(key), target, "-i" <> key <> target)
            ssh = Bool.pick(Args, String.is_empty(host), [],
                "-oBatchMode=yes" <> "-oConnectTimeout=10" <> opts)
            +dir = W.opt(args, "--data-dir", W.get(settings, "data")) ++ "/ssh_offsets"
            +base = dir ++ "/" ++ box
            src = W.opt(args, "--puf-dir", W.get(settings, "puf"))
            do IO<Unit>:
                tok : String <- env("PUF_ADMIN_TOKEN",
                    W.opt(args, "--admin-token", W.get(settings, "token")))
                out : String <- command("/usr/bin/mkdir", ["-p", "-m", "700", "--", dir])
                data : W.Bytes <- load(base, 0, 1048576)
                follow(Agent{url, tok, box, src, ssh, base}, W.params(String.lines(W.text(data))))

def mode(+args: Args, settings: W.Fields, init: Bool, url: String) -> IO(Unit):
    match init url:
        case True{} _:
            IO.pure(Unit, Unit{})
        case _ SNil{}:
            start(args, settings)
        case _ SCon{c, t}:
            +box = W.opt(args, "--box", "agent")
            +dir = W.opt(args, "--puf-dir", "")
            safe = String.is_empty(W.opt(args, "--ssh", "")) ||
                (String.starts_with(dir, "/") && safe_remote(dir))
            worker(args, settings, SCon{c, t}, box,
                safe && Sec.is_safe_rel_path(box) && Bool.not(String.contains(box, "/")))

@unsafe def run(+args: Args, help: Bool) -> IO(Unit):
    match help:
        case True{}:
            IO.print("puffer_tel_server [--host IP] [--port N] [--data-dir DIR] [--socket PATH]" ++
                "\n  [--puf-dir DIR] [--checkpoint-dir DIR] [--ui-dir DIR] [--eval-allow LIST]" ++
                "\n  [--admin-token TOK] [--read-token TOK] [--require-auth] [--local-no-auth]" ++
                "\n  [--share] [--r2-cmd BIN] [--agent URL --box NAME --puf-dir DIR]")
        case False{}:
            boot(args)

def boot(+args: Args) -> IO(Unit):
    do IO<Unit>:
        +home : String <- env("HOME", ".")
        +path : String = home ++ "/.config/puffertel/config"
        data : W.Bytes <- load(path, 0, 65536)
        settings : W.Fields <- configure(home, path, data)
        mode(args, settings, flag(args, "--init"), W.opt(args, "--agent", ""))

def main() -> IO(Unit):
    do IO<Unit>:
        raw : List<String> <- IO.args()
        +args : Args = W.args(raw)
        run(args, flag(args, "--help") || flag(args, "-h"))
