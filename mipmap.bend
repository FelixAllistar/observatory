import Base

# Pure 1D power-of-2 min/max/sum(mean) mipmap pyramid math & invariants.
# Modeled over Nat for exact overflow-free formal verification.

type MipBucket is Data:
    MipB{min_v: Nat, max_v: Nat, sum_v: Nat, count: Nat}

def singleton(+v: Nat) -> MipBucket:
    MipB{v, v, v, 1n}

def merge_bucket(a: MipBucket, b: MipBucket) -> MipBucket:
    match a b:
        case MipB{amin, amax, asum, acnt} MipB{bmin, bmax, bsum, bcnt}:
            MipB{Nat.min(amin, bmin), Nat.max(amax, bmax), Nat.add(asum, bsum), Nat.add(acnt, bcnt)}

def b_min(b: MipBucket) -> Nat:
    match b:
        case MipB{mn, _, _, _}:
            mn

def b_max(b: MipBucket) -> Nat:
    match b:
        case MipB{_, mx, _, _}:
            mx

def b_sum(b: MipBucket) -> Nat:
    match b:
        case MipB{_, _, sm, _}:
            sm

def b_count(b: MipBucket) -> Nat:
    match b:
        case MipB{_, _, _, cn}:
            cn

def half_nat(n: Nat) -> Nat:
    match n:
        case 0n:
            0n
        case 1n:
            0n
        case 2n+p:
            1n+half_nat(p)

def parent_index(idx: Nat) -> Nat:
    half_nat(idx)

def is_complete_pair(idx: Nat) -> Bool:
    match idx:
        case 0n:
            False{}
        case 1n:
            True{}
        case 2n+p:
            is_complete_pair(p)

def buckets_at_level(total: Nat, level: Nat) -> Nat:
    match level:
        case 0n:
            total
        case 1n+p:
            half_nat(buckets_at_level(total, p))

def select_level.go(fuel: Nat, +pts: Nat, +target: Nat, +level: Nat) -> Nat:
    match fuel:
        case 0n:
            level
        case 1n+fp:
            Bool.pick(Nat, Nat.is_le(pts, target), level,
                select_level.go(fp, half_nat(pts), target, 1n+level))

def select_level(+points: Nat, +target: Nat, fuel: Nat) -> Nat:
    select_level.go(fuel, points, target, 0n)

# Count first so multiplication recurses over samples. The two products
# are the exact cross-multiplied bounds on the mean, without division.
def valid(b: MipBucket) -> Bool:
    match b:
        case MipB{mn, mx, +sm, +n}:
            Bool.and(Nat.is_le(1n, n),
                Bool.and(Nat.is_le(Nat.mul(n, mn), sm), Nat.is_le(sm, Nat.mul(n, mx))))

# A nonempty stream can be folded incrementally or in adjacent chunks.
def extend(samples: List<&2, Nat>, bucket: MipBucket) -> MipBucket:
    match samples:
        case Nil{}:
            bucket
        case Con{v, t}:
            extend(t, merge_bucket(bucket, singleton(v)))
