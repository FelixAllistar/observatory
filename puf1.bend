import Base

# PUF1 little-endian binary frame header & validation logic.
# Magic "PUF1" = 0x31465550 = 826692944.

def magic_puf1() -> U32:
    826692944

def header_bytes() -> U32:
    16

def max_frame_bytes() -> U32:
    2097152

def type_run_init() -> U32:
    1

def type_schema_add() -> U32:
    2

def type_tick() -> U32:
    3

def type_ckpt() -> U32:
    4

def type_eval_frame() -> U32:
    5

def type_run_end() -> U32:
    6

def is_valid_magic(m: U32) -> Bool:
    U32.is_eq(m, 826692944)

def is_valid_type(+t: U32) -> Bool:
    Bool.and(U32.is_ge(t, 1), U32.is_le(t, 6))

def metric_stride(+flags: U32) -> U32:
    width = Bool.pick(U32, U32.is_ne(U32.and(flags, 1), 0), 8, 4)
    U32.add(width, Bool.pick(U32, U32.is_ne(U32.and(flags, 2), 0), 2, 0))

def is_valid_tick_payload(pb: U32, +aux: U32, flags: U32) -> Bool:
    # For accepted counts the largest product is 1023 * 10.
    Bool.and(U32.is_le(aux, 1023), U32.is_eq(pb, U32.add(16, U32.mul(aux, metric_stride(flags)))))

def within(+pb: U32, lo: U32, hi: U32) -> Bool:
    Bool.and(U32.is_ge(pb, lo), U32.is_le(pb, hi))

def is_valid_payload(+t: U32, +pb: U32, aux: U32, flags: U32) -> Bool:
    Bool.pick(Bool, U32.is_eq(t, 1), within(pb, 24, 262144),
    Bool.pick(Bool, U32.is_eq(t, 2), within(pb, 4, 65536),
    Bool.pick(Bool, U32.is_eq(t, 3), is_valid_tick_payload(pb, aux, flags),
    Bool.pick(Bool, U32.is_eq(t, 4), within(pb, 32, 65536),
    Bool.pick(Bool, U32.is_eq(t, 5), within(pb, 32, max_frame_bytes()),
    Bool.pick(Bool, U32.is_eq(t, 6), U32.is_eq(pb, 24), False{}))))))

def validate_header(m: U32, +t: U32, +fl: U32, +ax: U32, +pb: U32) -> Bool:
    Bool.and(
        is_valid_magic(m),
        Bool.and(is_valid_type(t), is_valid_payload(t, pb, ax, fl)))

# Overflow-free sequence gap count over Nat:
# Returns max(0, next_seq - prev_seq - 1).
def seq_gap_nat(prev: Nat, next: Nat) -> Nat:
    Nat.sub(Nat.sub(next, prev), 1n)

def seq_gap_u32.if(+prev: U32, +next: U32, has_gap: Bool) -> U32:
    match has_gap:
        case False{}:
            0
        case True{}:
            U32.sub(U32.sub(next, prev), 1)

def seq_gap_u32(+prev: U32, +next: U32) -> U32:
    seq_gap_u32.if(prev, next, U32.is_gt(next, prev))

# Per source and run. Identity is established before comparing wire counters.
# A retransmission needs an exact stored frame match at the supplied sequence.
type Identity is Data:
    SameGeneration{}
    VerifiedChange{}
    UnverifiedChange{}

type Sequence is Data:
    Duplicate{}
    Next{}
    Gap{d: U32}
    Conflict{}
    Restart{}

def forward(+delta: U32) -> Sequence:
    Bool.pick(Sequence, U32.is_eq(delta, 1), Next{}, Gap{U32.sub(delta, 1)})

def classify_sequence(id: Identity, +prev: U32, +seq: U32, identical: Bool) -> Sequence:
    match id:
        case VerifiedChange{}:
            Restart{}
        case UnverifiedChange{}:
            Conflict{}
        case SameGeneration{}:
            Bool.pick(Sequence, U32.is_gt(seq, prev), forward(U32.sub(seq, prev)),
                Bool.pick(Sequence, identical, Duplicate{}, Conflict{}))

# Structural payload checks after a valid header. Inputs are decoded u16
# fields and the actual length entries / sparse ids, in wire order.
type ConfigLength is Data:
    KV{key: Nat, value: Nat}

def config_size(xs: List<&2, ConfigLength>) -> Nat:
    match xs:
        case Nil{}:
            0n
        case Con{KV{k, v}, t}:
            4n+Nat.add(k, Nat.add(v, config_size(t)))

def init_shape(pb: Nat, a: Nat, b: Nat, c: Nat, +num: Nat, +xs: List<&2, ConfigLength>) -> Bool:
    Bool.and(Nat.is_le(num, 4096n), Bool.and(Nat.is_eq(num, List.length(&2, ConfigLength, xs)),
        Nat.is_eq(pb, 24n+Nat.add(a, Nat.add(b, Nat.add(c, config_size(xs)))))))

def names_size(xs: List<&2, Nat>) -> Nat:
    match xs:
        case Nil{}:
            0n
        case Con{n, t}:
            2n+Nat.add(n, names_size(t))

def schema_shape(pb: Nat, base: Nat, +num: Nat, +xs: List<&2, Nat>) -> Bool:
    Bool.and(Nat.is_le(Nat.add(base, num), 1023n),
        Bool.and(Nat.is_eq(num, List.length(&2, Nat, xs)), Nat.is_eq(pb, 4n+names_size(xs))))

def sparse_ids(xs: List<&2, Nat>) -> Bool:
    match xs:
        case Nil{}:
            True{}
        case Con{n, t}:
            Bool.and(Nat.is_lt(n, 1023n), sparse_ids(t))

def metrics_shape(flags: U32, aux: Nat, +ids: List<&2, Nat>) -> Bool:
    Bool.or(U32.is_eq(U32.and(flags, 2), 0),
        Bool.and(Nat.is_eq(aux, List.length(&2, Nat, ids)), sparse_ids(ids)))

def ckpt_shape(pb: Nat, a: Nat, b: Nat) -> Bool:
    Nat.is_eq(pb, 32n+Nat.add(a, b))

def eval_shape(pb: Nat, fmt: U32, w: Nat, h: Nat) -> Bool:
    Bool.or(U32.is_ne(fmt, 3), Nat.is_eq(pb, 32n+Nat.mul(4n, Nat.mul(w, h))))
