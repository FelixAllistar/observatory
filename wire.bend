import Base

def Bytes() -> Data:
    List<&2, U32>

def len(b: Bytes) -> U32:
    U32.from_nat(List.length(&2, U32, b))

def skip(b: Bytes, n: U32) -> Bytes:
    List.drop(&2, U32, b, U32.to_nat(n))

def take(b: Bytes, n: U32) -> Bytes:
    List.take(&2, U32, b, U32.to_nat(n))

def cat(a: Bytes, b: Bytes) -> Bytes:
    List.append(&2, U32, a, b)

def at(b: Bytes, i: U32) -> U32:
    Maybe.default(&2, U32, List.get(&2, U32, b, U32.to_nat(i)), 0)

def short(+b: Bytes) -> U32:
    (at(b, 0) + at(b, 1) * 256 : U32)

def word(+b: Bytes) -> U32:
    (short(b) + short(skip(b, 2)) * 65536 : U32)

# Divide the upper 48 bits first so every intermediate fits Bend's Nat.
def wide(+b: Bytes) -> String:
    +top = (U32.to_nat(word(skip(b, 4))) * 65536n + U32.to_nat(short(skip(b, 2))) : Nat)
    +bottom = ((top % 100000n) * 65536n + U32.to_nat(short(b)) : Nat)
    +q = ((top / 100000n) * 65536n + bottom / 100000n : Nat)
    +r = Nat.show((bottom % 100000n : Nat))
    pad = String.repeat("0", (5n - String.length(r) : Nat))
    Bool.pick(String, Nat.is_eq(q, 0n), r, Nat.show(q) ++ pad ++ r)

def pack(+x: U32, tail: Bytes) -> Bytes:
    (x % 256 : U32) <> ((x >> 8n) % 256 : U32) <>
    ((x >> 16n) % 256 : U32) <> (x >> 24n : U32) <> tail

def float(x: U32) -> F32:
    U32{w} = x
    F32{w}

def fp(b: Bytes) -> F32:
    float(word(b))

def bytes(s: String) -> Bytes:
    match s:
        case SNil{}:
            []
        case SCon{c, t}:
            Char.to_u32(c) <> bytes(t)

def text(b: Bytes) -> String:
    match b:
        case Nil{}:
            ""
        case Con{h, t}:
            SCon{Chr{h}, text(t)}

def num(s: String, d: U32) -> U32:
    Maybe.default(&2, U32, U32.read(s), d)

def fallback(+s: String, d: String) -> String:
    Bool.pick(String, String.is_empty(s), d, s)

def args(xs: List<String>) -> List<&2, String>:
    match xs:
        case Nil{}:
            []
        case Con{h, t}:
            h <> args(t)

def opt(xs: List<&2, String>, +key: String, d: String) -> String:
    match xs:
        case Con{h, Con{+v, t}}:
            Bool.pick(String, String.eq(h, key), v, opt(v <> t, key, d))
        case _:
            d

def digit(+x: U32) -> Char:
    Chr{(x + Bool.pick(U32, (x < 10 : U32), 48, 87) : U32)}

def hex(b: Bytes) -> String:
    match b:
        case Nil{}:
            ""
        case Con{+h, t}:
            hex(t) ++ SCon{digit((h / 16 : U32)), SCon{digit((h % 16 : U32)), ""}}

def split(+s: String, c: Char) -> String & String:
    +h = Maybe.default(&2, String, List.head(&2, String, String.split(s, c)), "")
    (h, String.drop(s, 1n+String.length(h)))

def unhex(+c: Char) -> U32:
    +n = Char.to_u32(Char.to_lower(c))
    Bool.pick(U32, Char.is_digit(c), (n - 48 : U32),
        Bool.pick(U32, (n >= 97 : U32) && (n <= 102 : U32), (n - 87 : U32), 256))

def decode(s: String) -> String:
    match s:
        case SNil{}:
            ""
        case SCon{Chr{37}, SCon{a, SCon{b, t}}}:
            +v = (unhex(a) * 16 + unhex(b) : U32)
            SCon{Chr{Bool.pick(U32, (v < 256 : U32), v, 0)}, decode(t)}
        case SCon{Chr{43}, t}:
            SCon{' ', decode(t)}
        case SCon{h, t}:
            SCon{h, decode(t)}

def encode(s: String) -> String:
    match s:
        case SNil{}:
            ""
        case SCon{Chr{+n}, t}:
            SCon{'%', SCon{digit((n / 16 : U32)), SCon{digit((n % 16 : U32)), encode(t)}}}

type Entry is Data:
    Field{key: String, value: String}

def Fields() -> Data:
    List<&2, Entry>

def get(xs: Fields, +key: String) -> String:
    match xs:
        case Nil{}:
            ""
        case Con{Field{k, v}, t}:
            Bool.pick(String, String.eq(k, key), v, get(t, key))

def has(xs: Fields, +key: String) -> Bool:
    match xs:
        case Nil{}:
            False{}
        case Con{Field{k, _}, t}:
            String.eq(k, key) || has(t, key)

def param(p: String & String) -> Entry:
    (k, v) = p
    Field{decode(k), decode(v)}

def params(xs: List<&2, String>) -> Fields:
    match xs:
        case Nil{}:
            []
        case Con{h, t}:
            param(split(String.trim(h), '=')) <> params(t)

def header(p: String & String) -> Entry:
    (k, v) = p
    Field{String.to_lower(String.trim(k)), String.trim(v)}

def headers(xs: List<&2, String>) -> Fields:
    match xs:
        case Nil{}:
            []
        case Con{h, t}:
            header(split(h, ':')) <> headers(t)

def boundary(b: Bytes, +n: U32) -> U32:
    match b:
        case Con{13, Con{10, Con{13, Con{10, _}}}}:
            (n + 4 : U32)
        case Con{_, t}:
            boundary(t, (n + 1 : U32))
        case Nil{}:
            0

def Recv() -> Type:
    Result<&1, &1, U32 & String, Maybe<&1, Bytes>>

def Send() -> Type:
    Result<&1, &1, (U32 & String) & Bytes, Unit>

def chunk(r: Poll<&1, &1, Recv, Unit>) -> Bytes:
    match r:
        case Ready{Done{Some{b}}}:
            b
        case _:
            []

def unpack(p: Socket & Poll<&1, &1, Recv, Unit>) -> Socket & Bytes:
    (s, r) = p
    (s, chunk(r))

def read(s: Socket, n: U32) -> IO(Socket & Bytes):
    do IO<Socket & Bytes>:
        p : Socket & Poll<&1, &1, Recv, Unit> <- TCP.try_recv_bytes(s, n, 5000)
        return unpack(p)

def sent(p: Socket & Send) -> Socket:
    (s, _) = p
    s

def send(s: Socket, b: Bytes) -> IO(Socket):
    do IO<Socket>:
        p : Socket & Send <- TCP.send_bytes(s, b)
        return sent(p)

def json_chars(s: String) -> String:
    match s:
        case SNil{}:
            ""
        case SCon{Chr{+n}, t}:
            esc = "\\u00" ++ SCon{digit((n / 16 : U32)), SCon{digit((n % 16 : U32)), ""}}
            Bool.pick(String, (n < 32 : U32) || U32.is_eq(n, 34) || U32.is_eq(n, 92),
                esc, SCon{Chr{n}, ""}) ++ json_chars(t)

def quote(s: String) -> String:
    "\"" ++ json_chars(s) ++ "\""

def head(s: String) -> U32:
    match s:
        case SNil{}:
            0
        case SCon{Chr{n}, _}:
            n

def rest(s: String) -> String:
    String.trim_start(String.drop(s, 1n))

def quoted(s: String, acc: String) -> String & String:
    match s:
        case SNil{}:
            ("", "")
        case SCon{Chr{34}, t}:
            (String.reverse(acc), String.trim_start(t))
        case SCon{Chr{92}, SCon{Chr{117}, SCon{Chr{48}, SCon{Chr{48}, SCon{a, SCon{b, t}}}}}}:
            quoted(t, SCon{Chr{(unhex(a) * 16 + unhex(b) : U32)}, acc})
        case SCon{Chr{92}, SCon{+c, t}}:
            quoted(t, SCon{Bool.pick(Char, Char.is_eq(c, '/'), '/', Chr{0}), acc})
        case SCon{c, t}:
            quoted(t, SCon{c, acc})

def atom(s: String, acc: String) -> String & String:
    match s:
        case SNil{}:
            (String.trim(String.reverse(acc)), "")
        case SCon{Chr{44}, t}:
            (String.trim(String.reverse(acc)), SCon{',', t})
        case SCon{Chr{125}, t}:
            (String.trim(String.reverse(acc)), SCon{'}', t})
        case SCon{c, t}:
            atom(t, SCon{c, acc})

def value(+s: String, c: U32) -> String & String:
    match c:
        case 34:
            quoted(String.drop(s, 1n), "")
        case _:
            atom(s, "")

def first(p: String & String) -> String:
    (a, _) = p
    a

def second(p: String & String) -> String:
    (_, b) = p
    b

type Json is Data:
    Str{s: String}
    Num{v: String}
    Obj{items: List<&2, Member>}
    Arr{values: List<&2, Member>}
    Bad{}

type Member is Data:
    Item{k: String, val: Json}

type Parsed is Data:
    Got{v: Json, tail: String}

def scalar(pair: String & String, string: Bool) -> Parsed:
    (+v, t) = pair
    Got{Bool.pick(Json, string, Str{v}, Num{v}), t}

@unsafe def parse(+s: String, c: U32, depth: Nat) -> Parsed:
    match c depth:
        case _ 0n:
            Got{Bad{}, ""}
        case 123 1n+d:
            members(rest(s), 125, d, [], True{})
        case 91 1n+d:
            members(rest(s), 93, d, [], True{})
        case 34 _:
            scalar(quoted(String.drop(s, 1n), ""), True{})
        case _ _:
            scalar(atom(s, ""), False{})

@unsafe def members(+s: String, +end: U32, d: Nat, xs: List<&2, Member>,
    empty: Bool) -> Parsed:
    member(s, end, d, xs, U32.is_eq(head(s), end) && empty, U32.is_eq(end, 125))

@unsafe def member(+s: String, +end: U32, +d: Nat, +xs: List<&2, Member>,
    done: Bool, obj: Bool) -> Parsed:
    match done obj:
        case True{} +o:
            +vs = List.reverse(&2, Member, xs)
            Got{Bool.pick(Json, o, Obj{vs}, Arr{vs}), rest(s)}
        case False{} True{}:
            +p = quoted(String.drop(s, 1n), "")
            +t = second(p)
            +v = rest(t)
            after(parse(v, head(v), d), first(p), end, d, xs,
                U32.is_eq(head(s), 34) && U32.is_eq(head(t), 58))
        case False{} False{}:
            after(parse(s, head(s), d), "", end, d, xs, True{})

@unsafe def after(p: Parsed, k: String, +end: U32, d: Nat, xs: List<&2, Member>,
    +ok: Bool) -> Parsed:
    Got{v, +t} = p
    more(t, end, d, Item{k, v} <> xs, ok && U32.is_eq(head(t), end),
        ok && U32.is_eq(head(t), 44))

@unsafe def more(t: String, end: U32, d: Nat, xs: List<&2, Member>,
    done: Bool, comma: Bool) -> Parsed:
    match done comma:
        case True{} _:
            members(t, end, d, xs, True{})
        case _ True{}:
            members(rest(t), end, d, xs, False{})
        case _ _:
            Got{Bad{}, ""}

def result(p: Parsed) -> Json:
    match p:
        case Got{v, SNil{}}:
            v
        case _:
            Bad{}

def json(s: String) -> Json:
    +t = String.trim(s)
    result(parse(t, head(t), 8n))

def lookup(xs: List<&2, Member>, +key: String) -> Json:
    match xs:
        case Nil{}:
            Bad{}
        case Con{Item{k, v}, t}:
            Bool.pick(Json, String.eq(k, key), v, lookup(t, key))

def field(j: Json, key: String) -> Json:
    match j:
        case Obj{xs}:
            lookup(xs, key)
        case _:
            Bad{}

def str(j: Json) -> String:
    match j:
        case Str{s}:
            s
        case _:
            ""

def list(j: Json) -> List<&2, Member>:
    match j:
        case Arr{xs}:
            xs
        case _:
            []

def strings(xs: List<&2, Member>) -> List<&2, String>:
    match xs:
        case Nil{}:
            []
        case Con{Item{_, v}, t}:
            str(v) <> strings(t)
