import Base

# PTJ2 after decoding and resolving mixed batches at run boundaries.
# run_id is an interned immutable (run hash, producer generation) key.
# The same source may therefore contribute to many distinct runs.
type Record is Data:
    Entry{ordinal: Nat, source: Nat, run_id: Nat, frames: List<&2, Word(8n)>}

type Journal is Data:
    End{}
    Segment{records: List<&2, Record>, rest: Journal}

type Generation is Data:
    Gen{number: Nat, journal: Journal, metadata: List<&2, Word(8n)>, ledger: List<&2, Nat>}

def flatten(j: Journal) -> List<&2, Record>:
    match j:
        case End{}:
            Nil{}
        case Segment{rs, rest}:
            List.append(&2, Record, rs, flatten(rest))

def append(j: Journal, r: Record) -> Journal:
    match j:
        case End{}:
            Segment{Con{r, Nil{}}, End{}}
        case Segment{rs, rest}:
            Segment{rs, append(rest, r)}

def compact(j: Journal) -> Journal:
    Segment{flatten(j), End{}}

def targets(key: Nat, r: Record) -> Bool:
    match r:
        case Entry{_, _, id, _}:
            Nat.is_eq(key, id)

def retain(hit: Bool, r: Record, tail: List<&2, Record>) -> List<&2, Record>:
    match hit:
        case True{}:
            tail
        case False{}:
            Con{r, tail}

def survivors(+key: Nat, rs: List<&2, Record>) -> List<&2, Record>:
    match rs:
        case Nil{}:
            Nil{}
        case Con{+r, tail}:
            retain(targets(key, r), r, survivors(key, tail))

def delete(+key: Nat, j: Journal) -> Journal:
    match j:
        case End{}:
            End{}
        case Segment{rs, rest}:
            Segment{survivors(key, rs), delete(key, rest)}

def contains(+key: Nat, rs: List<&2, Record>) -> Bool:
    match rs:
        case Nil{}:
            False{}
        case Con{r, t}:
            Bool.or(targets(key, r), contains(key, t))

# Publication is the only change to the durable generation pointer.
# A Published state carries a fully flushed and verified replacement.
type CommitState is Data:
    Staged{live: Generation, candidate: Generation}
    Published{previous: Generation, current: Generation}

def publish(tx: CommitState) -> CommitState:
    match tx:
        case Staged{old, new}:
            Published{old, new}
        case Published{old, new}:
            Published{old, new}

def crash(tx: CommitState) -> Generation:
    match tx:
        case Staged{old, _}:
            old
        case Published{_, new}:
            new

def stage_append(+live: Generation, r: Record, ledger: List<&2, Nat>) -> CommitState:
    match live:
        case Gen{+n, +j, +meta, old_ledger}:
            Staged{Gen{n, j, meta, old_ledger}, Gen{1n+n, append(j, r), meta, ledger}}

def finish(+tx: CommitState, durable: Bool) -> Generation:
    crash(Bool.pick(CommitState, durable, publish(tx), tx))

# The PTJ2 decoder supplies a length- and checksum-verified prefix,
# the position reached, the independently published boundary, and the
# entire original byte image. Never infer commitment from suffix size.
type Suffix is Data:
    AtEnd{}
    PartialFrame{}
    BadFrame{}

type Scan is Data:
    Absent{}
    Scanned{prefix: Journal, reached: Nat, published: Nat, suffix: Suffix, original: List<&2, Word(8n)>}

type RecoveryResult is Data:
    Clean{committed: Journal}
    IncompleteTail{committed: Journal}
    Corrupt{offset: Nat, untouched: List<&2, Word(8n)>}
    Missing{}

def decide(j: Journal, pos: Nat, bytes: List<&2, Word(8n)>, boundary: Bool, tail: Suffix) -> RecoveryResult:
    match boundary tail:
        case False{} _:
            Corrupt{pos, bytes}
        case True{} BadFrame{}:
            Corrupt{pos, bytes}
        case True{} AtEnd{}:
            Clean{j}
        case True{} PartialFrame{}:
            IncompleteTail{j}

def recover(scan: Scan) -> RecoveryResult:
    match scan:
        case Absent{}:
            Missing{}
        case Scanned{j, +pos, published, tail, bytes}:
            decide(j, pos, bytes, Nat.is_eq(pos, published), tail)

def history(g: Generation) -> List<&2, Record>:
    match g:
        case Gen{_, j, _, _}:
            flatten(j)
