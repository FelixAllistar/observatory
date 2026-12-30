import Base
import ./journal.bend as J

# A trusted inventory reader enumerates the exact generation in canonical
# path order. Each Nat identifies a (path, length, digest) tuple. Missing
# files, unreadable data and enumeration errors must never compare equal.
type Inventory is Data:
    Unreadable{}
    Files{entries: List<&2, Nat>}

type VerifyStatus is Data:
    Unverified{}
    Verified{}
    Rejected{}

type Snapshot is Data:
    Snap{image: J.Generation, manifest: List<&2, Nat>, status: VerifyStatus}

type BackupStore is Data:
    Store{newest_first: List<&2, Snapshot>}

def create(image: J.Generation, manifest: List<&2, Nat>) -> Snapshot:
    Snap{image, manifest, Unverified{}}

def exact(a: List<&2, Nat>, b: List<&2, Nat>) -> Bool:
    match a b:
        case Nil{} Nil{}:
            True{}
        case Con{x, xs} Con{y, ys}:
            Bool.and(Nat.is_eq(x, y), exact(xs, ys))
        case _ _:
            False{}

def check(expected: List<&2, Nat>, actual: Inventory) -> VerifyStatus:
    match actual:
        case Unreadable{}:
            Rejected{}
        case Files{xs}:
            Bool.pick(VerifyStatus, exact(expected, xs), Verified{}, Rejected{})

def verify(s: Snapshot, inspect: J.Generation -> Inventory) -> Snapshot:
    match s:
        case Snap{+image, +manifest, _}:
            Snap{image, manifest, check(manifest, inspect(image))}

def save(store: BackupStore, s: Snapshot) -> BackupStore:
    match store s:
        case Store{xs} Snap{g, m, Verified{}}:
            Store{Con{Snap{g, m, Verified{}}, xs}}
        case Store{xs} _:
            Store{xs}

type RestorePhase is Data:
    Idle{}
    Checking{}
    Staging{}
    RestoreReady{}
    Published{}

# Phases denote the last completed step, including at crash or failure.
# Only a previously verified snapshot whose staged copy passes a fresh
# inventory check can reach the generation pointer switch.
def switch(phase: RestorePhase, checked: VerifyStatus, tx: J.CommitState) -> J.CommitState:
    match phase checked:
        case Published{} Verified{}:
            J.publish(tx)
        case _ _:
            tx

def restore_tx(live: J.Generation, s: Snapshot, inspect: J.Generation -> Inventory,
    phase: RestorePhase) -> J.CommitState:
    match s:
        case Snap{+image, manifest, Verified{}}:
            switch(phase, check(manifest, inspect(image)), J.Staged{live, image})
        case Snap{image, _, _}:
            J.Staged{live, image}

def restore(live: J.Generation, s: Snapshot, inspect: J.Generation -> Inventory,
    phase: RestorePhase) -> J.Generation:
    J.crash(restore_tx(live, s, inspect, phase))

def has_good(xs: List<&2, Snapshot>) -> Bool:
    match xs:
        case Nil{}:
            False{}
        case Con{Snap{_, _, Verified{}}, _}:
            True{}
        case Con{_, rest}:
            has_good(rest)

def has_verified(store: BackupStore) -> Bool:
    match store:
        case Store{xs}:
            has_good(xs)

# Keep the requested newest entries, plus the first verified snapshot
# if it would have fallen outside the window. Even a zero quota is safe.
def retain(xs: List<&2, Snapshot>, n: Nat) -> List<&2, Snapshot>:
    match xs n:
        case Nil{} _:
            Nil{}
        case Con{Snap{g, m, Verified{}}, _} 0n:
            Con{Snap{g, m, Verified{}}, Nil{}}
        case Con{Snap{g, m, Verified{}}, t} 1n+k:
            Con{Snap{g, m, Verified{}}, List.take(&2, Snapshot, t, k)}
        case Con{_, t} 0n:
            retain(t, 0n)
        case Con{h, t} 1n+k:
            Con{h, retain(t, k)}

def prune(store: BackupStore, n: Nat) -> BackupStore:
    match store:
        case Store{xs}:
            Store{retain(xs, n)}

def precommit(p: RestorePhase) -> Bool:
    match p:
        case Published{}:
            False{}
        case _:
            True{}
