import Base

# One machine per (box, path). A complete fetch is bound to its producer
# generation. Ack is a durable hub reply on that generation's request
# channel. Stale-channel replies are discarded by the transport adapter.
type Pending is Data:
    NoRange{}
    Await{gen: Nat, start: Nat, end: Nat}

type SyncState is Data:
    Cursor{gen: Nat, local_off: Nat, durable_off: Nat, pending: Pending}

type SyncEvent is Data:
    Fetch{gen: Nat, start: Nat, end: Nat}
    FetchPartial{}
    TransportDrop{}
    Ack{end: Nat}
    Reject{}
    UnverifiedRestart{claimed: Nat}
    VerifiedRestart{new_gen: Nat}

def gen(s: SyncState) -> Nat:
    match s:
        case Cursor{g, _, _, _}:
            g

def local_off(s: SyncState) -> Nat:
    match s:
        case Cursor{_, x, _, _}:
            x

def durable_off(s: SyncState) -> Nat:
    match s:
        case Cursor{_, _, d, _}:
            d

def pending(s: SyncState) -> Pending:
    match s:
        case Cursor{_, _, _, p}:
            p

def invariant(+s: SyncState) -> Bool:
    Nat.is_le(local_off(s), durable_off(s))

def contiguous(+s: SyncState, g: Nat, x: Nat, y: Nat) -> Bool:
    Bool.and(Nat.is_eq(gen(s), g),
        Bool.and(Nat.is_eq(local_off(s), x), Nat.is_le(1n+local_off(s), y)))

def offer(+s: SyncState, p: Pending, +g: Nat, +x: Nat, +y: Nat) -> Pending:
    match p:
        case NoRange{}:
            Bool.pick(Pending, contiguous(s, g, x, y), Await{g, x, y}, NoRange{})
        case Await{a, b, c}:
            Await{a, b, c}

def match_range(+s: SyncState, p: Pending, +end: Nat) -> Bool:
    match p:
        case NoRange{}:
            False{}
        case Await{g, x, y}:
            Bool.and(Nat.is_eq(y, end), contiguous(s, g, x, end))

def matching_ack(+s: SyncState, e: SyncEvent) -> Bool:
    match e:
        case Ack{end}:
            match_range(s, pending(s), end)
        case _:
            False{}

def restart(+s: SyncState, e: SyncEvent) -> Bool:
    match e:
        case VerifiedRestart{g}:
            Bool.not(Nat.is_eq(gen(s), g))
        case _:
            False{}

def commit(+s: SyncState, +end: Nat, ok: Bool) -> SyncState:
    match ok:
        case True{}:
            Cursor{gen(s), end, Nat.max(durable_off(s), end), NoRange{}}
        case False{}:
            Cursor{gen(s), local_off(s), durable_off(s), NoRange{}}

def replace(+s: SyncState, g: Nat, different: Bool) -> SyncState:
    match different:
        case True{}:
            Cursor{g, 0n, 0n, NoRange{}}
        case False{}:
            s

def step(+s: SyncState, e: SyncEvent) -> SyncState:
    match e:
        case Fetch{g, x, y}:
            Cursor{gen(s), local_off(s), durable_off(s), offer(s, pending(s), g, x, y)}
        case FetchPartial{}:
            s
        case TransportDrop{}:
            Cursor{gen(s), local_off(s), durable_off(s), NoRange{}}
        case Reject{}:
            Cursor{gen(s), local_off(s), durable_off(s), NoRange{}}
        case Ack{+end}:
            commit(s, end, matching_ack(s, Ack{end}))
        case UnverifiedRestart{_}:
            s
        case VerifiedRestart{+g}:
            replace(s, g, restart(s, VerifiedRestart{g}))

# Reconnect using the restored source ledger, invalidating all in-flight
# requests. A different restored identity requires replay from zero.
def reconcile(+s: SyncState, +restored_gen: Nat, +durable: Nat) -> SyncState:
    Cursor{restored_gen, Bool.pick(Nat, Nat.is_eq(gen(s), restored_gen),
        Nat.min(local_off(s), durable), 0n), durable, NoRange{}}
