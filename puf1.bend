import Base

# PUF1 little-endian binary frame header & validation logic.
# Magic "PUF1" = 0x31465550 = 826692944.

def magic_puf1() -> U32:
    826692944

def header_bytes() -> U32:
    16

def max_frame_bytes() -> U32:
    524288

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

def is_valid_tick_payload(+pb: U32, +aux: U32, +flags: U32) -> Bool:
    sparse = U32.is_ne(U32.and(flags, 2), 0)
    f64_vals = U32.is_ne(U32.and(flags, 1), 0)
    +elem_sz = Bool.pick(U32, f64_vals, 8, 4)
    +per_item = Bool.pick(U32, sparse, U32.add(elem_sz, 2), elem_sz)
    # Check aux * per_item cannot overflow max_frame_bytes
    max_aux = U32.div(524288, per_item)
    aux_ok = U32.is_le(aux, max_aux)
    need = U32.add(16, U32.mul(aux, per_item))
    Bool.and(aux_ok, Bool.and(U32.is_ge(pb, need), U32.is_le(pb, 524288)))

def is_valid_payload(+t: U32, +pb: U32, +aux: U32, +flags: U32) -> Bool:
    in_cap = U32.is_le(pb, 524288)
    Bool.and(in_cap,
        Bool.pick(Bool, U32.is_eq(t, 1), U32.is_ge(pb, 24),
        Bool.pick(Bool, U32.is_eq(t, 2), U32.is_ge(pb, 4),
        Bool.pick(Bool, U32.is_eq(t, 3), is_valid_tick_payload(pb, aux, flags),
        Bool.pick(Bool, U32.is_eq(t, 4), U32.is_ge(pb, 32),
        Bool.pick(Bool, U32.is_eq(t, 5), U32.is_ge(pb, 32),
        Bool.pick(Bool, U32.is_eq(t, 6), U32.is_eq(pb, 24), False{})))))))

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
    seq_gap_u32.if(prev, next, U32.is_gt(next, U32.add(prev, 1)))
