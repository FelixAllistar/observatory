import Base
import ./wire.bend as W

type Hub is Data:
    Hub{host: String, port: U32, token: String}

def body(+b: W.Bytes, n: U32) -> W.Bytes:
    match n:
        case 0:
            []
        case k:
            Bool.pick(W.Bytes, String.eq(W.text(W.take(b, 12)), "HTTP/1.1 200"),
                W.skip(b, k), [])

@unsafe def recv(s: Socket, acc: W.Bytes) -> IO(W.Bytes):
    do IO<W.Bytes>:
        p : Socket & W.Bytes <- W.read(s, 65536)
        received(p, acc)

@unsafe def received(p: Socket & W.Bytes, acc: W.Bytes) -> IO(W.Bytes):
    match p:
        case (s, Nil{}):
            +b = List.reverse(&2, U32, acc)
            do IO<W.Bytes>:
                Socket.close(s)
                return body(b, W.boundary(b, 0))
        case (s, data):
            recv(s, W.cat(List.reverse(&2, U32, data), acc))

def connected(r: Result<&1, &1, U32 & String, Socket>, request: String) -> IO(W.Bytes):
    match r:
        case Fail{_}:
            IO.pure(W.Bytes, [])
        case Done{s}:
            do IO<W.Bytes>:
                t : Socket <- W.send(s, W.bytes(request))
                recv(t, [])

def get(hub: Hub, path: String) -> IO(W.Bytes):
    Hub{+host, port, +token} = hub
    auth = Bool.pick(String, String.is_empty(token), "",
        "Authorization: Bearer " ++ token ++ "\r\n")
    req = "GET " ++ path ++ " HTTP/1.1\r\nHost: " ++ host ++ "\r\n" ++ auth ++
        "Connection: close\r\n\r\n"
    do IO<W.Bytes>:
        r : Result<&1, &1, U32 & String, Socket> <- TCP.connect(host, port)
        connected(r, req)

# Rectangles use half-open pixel coordinates. Only crossed branches are split.
type Rect is Data:
    Rect{x: U32, y: U32, right: U32, bottom: U32, ink: U32}

def split(im: Image) -> Image:
    match im:
        case Pix{+c}:
            Qua{Pix{c}, Pix{c}, Pix{c}, Pix{c}}
        case Qua{a, b, c, d}:
            Qua{a, b, c, d}

@unsafe def paint(im: Image, +r: Rect, +x: U32, +y: U32, +s: U32) -> Image:
    Rect{+l, +t, +a, +b, color} = r
    miss = (a <= x : U32) || (b <= y : U32) || (l >= x + s : U32) || (t >= y + s : U32)
    full = (l <= x : U32) && (t <= y : U32) && (a >= x + s : U32) && (b >= y + s : U32)
    cover(im, r, x, y, (s / 2 : U32), color, miss, full)

@unsafe def cover(im: Image, r: Rect, x: U32, y: U32, h: U32, color: U32, miss: Bool,
    full: Bool) -> Image:
    match miss full:
        case True{} _:
            im
        case _ True{}:
            Pix{color}
        case _ _:
            quadrants(split(im), r, x, y, h)

@unsafe def quadrants(im: Image, +r: Rect, +x: U32, +y: U32, +h: U32) -> Image:
    match im:
        case Qua{a, b, c, d}:
            +u = (x + h : U32)
            +v = (y + h : U32)
            Qua{paint(a, r, x, y, h), paint(b, r, u, y, h),
                paint(c, r, x, v, h), paint(d, r, u, v, h)}
        case Pix{c}:
            Pix{c}

def rect(im: Image, +x: U32, +y: U32, w: U32, h: U32, ink: U32) -> Image:
    paint(im, Rect{x, y, (x + w : U32), (y + h : U32), ink}, 0, 0, 1024)

# Four-bit scanlines, top to bottom. Printable ASCII.
def glyph(c: U32) -> U32:
    font = {[
        0, 4473860, 11141120, 11513760, 7103424, 9454089,
        4868757, 4456448, 2376770, 4334116, 674304, 20032,
        68, 3584, 64, 1123400, 6920598, 4998222,
        14751375, 14770462, 10088721, 16310558, 6850198, 15798852,
        6908310, 6919953, 16448, 16452, 1197089, 57568,
        8659528, 14754820, 6921095, 6922137, 15329694, 7899271,
        15309214, 16312463, 16312456, 7900055, 10090905, 14959694,
        3215766, 10144425, 8947855, 10484121, 10345369, 6920598,
        15310472, 6920631, 15310505, 7889182, 14959684, 10066326,
        10066276, 10067961, 10053273, 10052676, 15803535, 6571078,
        8929825, 6431270, 4849664, 15,
        4194304, 27001, 8972702, 30855, 1145239, 28551,
        3427908, 31089, 8972697, 4211790, 1053078, 8957097,
        12862542, 43961, 59801, 27030, 59880, 31089,
        47240, 30432, 4514883, 39319, 39268, 39414,
        38505, 39281, 62031, 3441731, 4473924, 12853836,
        23040
    ] : W.Bytes}
    W.at(font, (c - 32 : U32))

@unsafe def dots(+n: Nat, im: Image, +bits: U32, +x: U32, +y: U32,
    +color: U32, +scale: U32) -> Image:
    match n:
        case 0n:
            im
        case 1n+p:
            +i = (23 - U32.from_nat(p) : U32)
            a = (x + i % 4 * scale : U32)
            b = (y + i / 4 * scale : U32)
            next = dot(im, a, b, color, scale, U32.is_ne((bits .&. 8388608 : U32), 0))
            dots(p, next, (bits << 1n : U32), x, y, color, scale)

def dot(im: Image, x: U32, y: U32, color: U32, +scale: U32, on: Bool) -> Image:
    match on:
        case True{}:
            rect(im, x, y, scale, scale, color)
        case False{}:
            im

def label(s: String, im: Image, +x: U32, +y: U32, +ink: U32) -> Image:
    match s:
        case SNil{}:
            im
        case SCon{Chr{c}, t}:
            next = dots(24n, im, glyph(c), x, y, ink, 2)
            label(t, next, (x + 10 : U32), y, ink)

def color(i: U32) -> U32:
    W.at([5167543, 7648255, 16692320, 13869567, 16742034], (i % 5 : U32))

def palette(i: U32) -> U32:
    W.at([1119775, 13190718, 4437352, 12750144, 4947688, 12081366, 3979458, 13159896,
        6713477, 16032310, 7268238, 16113498, 7907839, 14846207, 7333874, 16317180], i)

def cells(b: W.Bytes, im: Image, +i: U32) -> Image:
    match b:
        case Con{ch, Con{+c, Con{attr, Con{_, t}}}}:
            +x = (208 + i % 80 * 10 : U32)
            +y = (80 + i / 80 * 16 : U32)
            +rev = U32.is_ne((attr .&. 1 : U32), 0)
            +fg = palette((c % 16 : U32))
            +bg = palette((c / 16 : U32))
            base = rect(im, x, y, 10, 16, Bool.pick(U32, rev, fg, bg))
            out = dots(24n, base, glyph(ch), x, (y + 2 : U32), Bool.pick(U32, rev, bg, fg), 2)
            cells(t, out, (i + 1 : U32))
        case _:
            im

def dungeon(+b: W.Bytes, im: Image, valid: Bool) -> Image:
    match valid:
        case True{}:
            cells(W.skip(b, 48), im, 0)
        case False{}:
            label("WAITING FOR 80 X 24 CELLS", im, 500, 245, 8621729)

type Sample is Data:
    Pt{x: F32, lo: F32, hi: F32, mean: F32}

def Points() -> Data:
    List<&2, Sample>

def samples(n: Nat, +x: W.Bytes, +l: W.Bytes, +h: W.Bytes, +v: W.Bytes) -> Points:
    match n:
        case 0n:
            []
        case 1n+m:
            Pt{W.fp(x), W.fp(l), W.fp(h), W.fp(v)} <>
                samples(m, W.skip(x, 4), W.skip(l, 4), W.skip(h, 4), W.skip(v, 4))

def Lines() -> Data:
    List<&2, List<&2, Sample>>

def decode(n: Nat, +b: W.Bytes) -> Lines:
    match n:
        case 0n:
            []
        case 1n+m:
            +count = U32.min(512, W.word(W.skip(b, 8)))
            +size = (4 * count : U32)
            +x = W.skip(b, 16)
            +lo = W.skip(x, size)
            +hi = W.skip(lo, size)
            +v = W.skip(hi, size)
            samples(U32.to_nat(count), x, lo, hi, v) <> decode(m, W.skip(v, size))

type Bounds is Data:
    Limits{left: F32, right: F32, low: F32, high: F32}

def extend(b: Bounds, +x: F32, l: F32, h: F32) -> Bounds:
    Limits{a, c, u, v} = b
    Limits{F32.min(x, a), F32.max(x, c), F32.min(l, u), F32.max(h, v)}

def bounds(ps: Points, +b: Bounds) -> Bounds:
    match ps:
        case Nil{}:
            b
        case Con{Pt{x, l, h, +m}, t}:
            bounds(t, Bool.pick(Bounds, F32.is_eq(m, m), extend(b, x, l, h), b))

def limits(ls: Lines, b: Bounds) -> Bounds:
    match ls:
        case Nil{}:
            b
        case Con{p, t}:
            limits(t, bounds(p, b))

def norm(v: F32, +a: F32, b: F32, +size: F32) -> U32:
    d = F32.max(0.000001, (b - a : F32))
    F32.to_u32(F32.clamp(((v - a) / d * size : F32), 0.0, size))

def vertical(+y: F32, lo: F32, hi: F32) -> U32:
    (436 - norm(y, lo, hi, 324.0) : U32)

def interpolate(+a: U32, b: U32, t: F32) -> U32:
    F32.to_u32(F32.lerp(U32.to_f32(a), U32.to_f32(b), t))

type Pixel is Data:
    P{x: U32, top: U32, bottom: U32, mid: U32}

def point(p: Sample, b: Bounds) -> Pixel:
    Pt{x, l, h, m} = p
    Limits{a, c, +u, +v} = b
    P{(256 + norm(x, a, c, 732.0) : U32), vertical(h, u, v), vertical(l, u, v), vertical(m, u, v)}

@unsafe def stripe(n: Nat, im: Image, +from: Pixel, +to: Pixel, +ink: U32, +last: U32) -> Image:
    match n:
        case 0n:
            im
        case 1n+m:
            stripe_at(from, to, im, ink, last, m)

@unsafe def stripe_at(+from: Pixel, +to: Pixel, im: Image, +ink: U32, +last: U32, +m: Nat) -> Image:
    P{x, a, b, v} = from
    P{+y, c, d, w} = to
    +i = (y - U32.from_nat(m) : U32)
    +t = (U32.to_f32((i - x : U32)) / U32.to_f32(U32.max(1, (y - x : U32))) : F32)
    +top = interpolate(a, c, t)
    bottom = interpolate(b, d, t)
    +mid = interpolate(v, w, t)
    shade = (((ink >> 2n) .&. 4144959) + 1054752 : U32)
    band = rect(im, i, top, 1, (bottom - top + 1 : U32), shade)
    +lo = U32.min(last, mid)
    out = rect(band, i, lo, 1, (U32.max(last, mid) - lo + 2 : U32), ink)
    stripe(m, out, from, to, ink, mid)

def segment(im: Image, +a: Pixel, +b: Pixel, ink: U32) -> Image:
    P{+x, _, _, v} = a
    P{+y, _, _, w} = b
    n = Bool.pick(U32, (y > x : U32), (y - x : U32), 1)
    stripe(U32.to_nat(n), im, a, b, ink, v)

@unsafe def draw(ps: Points, im: Image, +b: Bounds, +ink: U32, prev: Maybe<&2, Pixel>) -> Image:
    match ps:
        case Nil{}:
            im
        case Con{Pt{x, l, h, +m}, t}:
            +p = point(Pt{x, l, h, m}, b)
            +valid = F32.is_eq(m, m)
            old = Maybe.default(&2, Pixel, prev, p)
            out = line(im, old, p, ink, valid)
            draw(t, out, b, ink, Bool.pick(Maybe<&2, Pixel>, valid, Some{p}, None{}))

def line(im: Image, a: Pixel, b: Pixel, ink: U32, valid: Bool) -> Image:
    match valid:
        case True{}:
            segment(im, a, b, ink)
        case False{}:
            im

def plot(ls: Lines, +b: Bounds, +i: U32, im: Image) -> Image:
    match ls:
        case Nil{}:
            im
        case Con{ps, t}:
            plot(t, b, (i + 1 : U32), draw(ps, im, b, color(i), None{}))

def chart(+ls: Lines, +b: Bounds, im: Image) -> Image:
    Limits{_, +x, +lo, +hi} = b
    grid = rect(rect(rect(im, 252, 112, 744, 1, 2766403), 252, 274, 744, 1, 2766403),
        252, 436, 744, 1, 2766403)
    top = label(String.take(F32.show(hi), 9n), grid, 252, 90, 8621729)
    base = label(String.take(F32.show(lo), 9n), top, 252, 446, 8621729)
    end = label(String.take(F32.show(x), 10n), base, 884, 446, 8621729)
    plot(ls, b, 0, end)

def Runs() -> Data:
    List<&2, W.Member>

def ids(rs: Runs) -> List<&2, String>:
    match rs:
        case Nil{}:
            []
        case Con{W.Item{_, r}, t}:
            W.str(W.field(r, "run_hash")) <> ids(t)

def sidebar(rs: Runs, +i: U32, +selected: U32, im: Image) -> Image:
    match rs:
        case Nil{}:
            im
        case Con{W.Item{_, +r}, t}:
            +y = (78 + i * 36 : U32)
            active = String.eq(W.str(W.field(r, "status")), "running")
            bg = Bool.pick(U32, U32.is_eq(selected, i), 2437702, 1318190)
            row = rect(im, 8, (y - 10 : U32), 180, 32, bg)
            dot = Bool.pick(U32, active, 5167543, 7504018)
            mark = rect(rect(row, 14, y, 3, 12, color(i)), 24, (y + 2 : U32), 8, 8, dot)
            name = W.fallback(W.str(W.field(r, "run_id")), W.str(W.field(r, "run_hash")))
            sidebar(t, (i + 1 : U32), selected,
                label(String.take(name, 14n), mark, 40, y, 14936823))

def shell() -> Image:
    base = rect(Pix{790551}, 0, 0, 196, 512, 1318190)
    title = label("PUFFER / TEL", base, 18, 24, 5167543)
    bar = rect(title, 196, 58, 828, 1, 2766403)
    label("UP DOWN  RUN     LEFT RIGHT  METRIC     TAB  CHART/EVAL     R  REFRESH     Q  QUIT",
        bar, 204, 486, 8621729)

@unsafe def present(+h: Hub, +rs: Runs, +index: U32, +metric: String, hash: String,
    eval: Bool) -> IO(Image):
    match eval:
        case True{}:
            im = label("EVAL   /   NETHACK", sidebar(rs, 0, index, shell()), 216, 24, 14936823)
            do IO<Image>:
                +b : W.Bytes <- get(h, "/api/eval/latest?run=" ++ hash)
                return dungeon(b, im, U32.is_eq(W.len(b), 7728) && U32.is_eq(W.at(b, 32), 3) &&
                    U32.is_eq(W.short(W.skip(b, 28)), 80) && U32.is_eq(W.short(W.skip(b, 30)), 24))
        case False{}:
            title = "LIVE   /   " ++ String.take(metric, 40n) ++ "   /   STEPS"
            im = label(title, sidebar(rs, 0, index, shell()), 216, 24, 14936823)
            path = "/api/series?runs=" ++ String.join(ids(rs), ",") ++
                "&buckets=366&x=steps&metric=" ++ W.encode(metric)
            do IO<Image>:
                +b : W.Bytes <- get(h, path)
                +n : U32 = U32.min(11, W.word(W.skip(b, 4)))
                +ls : Lines = decode(U32.to_nat(n), W.skip(b, 16))
                +inf : F32 = W.float(2139095040)
                +neg : F32 = W.float(4286578688)
                graph(ls, limits(ls, Limits{inf, neg, inf, neg}), im, W.word(b))

def graph(ls: Lines, +bounds: Bounds, +im: Image, magic: U32) -> IO(Image):
    Limits{_, _, lo, hi} = bounds
    IO.pure(Image, Bool.pick(Image, U32.is_eq(magic, 827541072) && (lo <= hi : F32),
        chart(ls, bounds, im), label("WAITING FOR SAMPLES", im, 500, 240, 8621729)))

type Controls is Data:
    Keys{run: U32, metric: U32, eval: Bool, refresh: Bool, quit: Bool}

def key(s: Controls, +c: U32) -> Controls:
    Keys{+r, +m, e, _, _} = s
    a = Bool.pick(U32, U32.is_eq(c, 63232), (r - 1 : U32),
        (r + Bool.to_u32(U32.is_eq(c, 63233)) : U32))
    b = Bool.pick(U32, U32.is_eq(c, 63234), (m - 1 : U32),
        (m + Bool.to_u32(U32.is_eq(c, 63235)) : U32))
    toggle = U32.is_eq(c, 9) || U32.is_eq(c, 101)
    Keys{a, b, U32.is_ne(Bool.to_u32(e), Bool.to_u32(toggle)), True{},
        U32.is_eq(c, 27) || U32.is_eq(c, 113)}

def events(es: List<Event>, s: Controls) -> Controls:
    match es:
        case Nil{}:
            s
        case Con{Close{}, _}:
            key(s, 113)
        case Con{Key{code, True{}}, t}:
            events(t, key(s, code))
        case Con{_, t}:
            events(t, s)

def cycle(+i: U32, +n: U32) -> U32:
    Bool.pick(U32, U32.is_eq(i, 4294967295), (n - 1 : U32), (i % n : U32))

def selected(m: W.Member) -> W.Json:
    W.Item{_, j} = m
    j

type Screen is Data:
    Screen{keys: Controls, image: Image}

def render(h: Hub, +rs: Runs, i: U32, j: U32, +eval: Bool, online: Bool) -> IO(Screen):
    match rs:
        case Nil{}:
            s = Bool.pick(String, online, "WAITING FOR RUNS", "WAITING FOR HUB")
            IO.pure(Screen, Screen{Keys{0, 0, eval, False{}, False{}},
                label(s, shell(), 508, 244, 5167543)})
        case Con{+first, +tail}:
            +all = {first <> tail : Runs}
            +active = cycle(i, U32.from_nat(List.length(&2, W.Member, all)))
            +a = (active % 11 : U32)
            page = List.drop(&2, W.Member, all, U32.to_nat((active - a : U32)))
            +runs = List.take(&2, W.Member, page, 11n)
            +r = selected(Maybe.default(&2, W.Member,
                List.get(&2, W.Member, runs, U32.to_nat(a)), first))
            +names = W.strings(W.list(W.field(r, "metrics")))
            +b = cycle(j, U32.max(1, U32.from_nat(List.length(&2, String, names))))
            name = Maybe.default(&2, String, List.get(&2, String, names, U32.to_nat(b)), "")
            do IO<Screen>:
                im : Image <- present(h, runs, a, name, W.str(W.field(r, "run_hash")), eval)
                return Screen{Keys{active, b, eval, False{}, False{}}, im}

def refresh(+h: Hub, s: Controls) -> IO(Screen):
    Keys{i, j, e, _, _} = s
    do IO<Screen>:
        +b : W.Bytes <- get(h, "/api/runs")
        rs : Runs = W.list(W.field(W.json(W.text(b)), "runs"))
        render(h, rs, i, j, e, U32.is_ne(W.len(b), 0))

@unsafe def show(w: Window, h: Hub, screen: Screen, left: U32, age: U32) -> IO(Unit):
    Screen{s, im} = screen
    do IO<Unit>:
        p : Window & Image & List<Event> <- Window.frame(w, im)
        turn(p, h, s, left, age)

@unsafe def turn(p: Window & Image & List<Event>, h: Hub, s: Controls, +left: U32,
    +age: U32) -> IO(Unit):
    (w, im, es) = p
    do IO<Unit>:
        IO.sleep(32)
        loop(w, h, events(es, s), im, (left - 1 : U32), (age + 1 : U32))

@unsafe def loop(w: Window, h: Hub, +s: Controls, im: Image, +left: U32, +age: U32) -> IO(Unit):
    Keys{_, _, _, dirty, quit} = s
    step(w, h, s, im, left, age, quit || U32.is_eq(left, 0), dirty || (age >= 24 : U32))

@unsafe def step(w: Window, +h: Hub, s: Controls, im: Image, left: U32, age: U32,
    quit: Bool, dirty: Bool) -> IO(Unit):
    match quit dirty:
        case True{} _:
            Window.close(w)
        case _ True{}:
            do IO<Unit>:
                next : Screen <- refresh(h, s)
                show(w, h, next, left, 0)
        case _ _:
            show(w, h, Screen{s, im}, left, age)

def main() -> IO(Unit):
    do IO<Unit>:
        args : List<String> <- IO.args()
        +a : List<&2, String> = W.args(args)
        h : Hub = Hub{W.opt(a, "--hub", "127.0.0.1"), W.num(W.opt(a, "--port", ""), 8420),
            W.opt(a, "--token", "")}
        n : U32 = W.num(W.opt(a, "--smoke-frames", ""), 4294967295)
        e : Bool = String.eq(W.opt(a, "--view", ""), "eval")
        w : Window <- IO.try(Window, Window.open("PufferTel", 1024, 512))
        loop(w, h, Keys{0, 0, e, True{}, False{}}, Pix{0}, n, 0)
