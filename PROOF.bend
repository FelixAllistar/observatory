import Base
import ./LAWS.bend as Laws
import ./puf1.bend as Puf
import ./mipmap.bend as Mip
import ./security.bend as Sec
import ./journal.bend as J
import ./backup.bend as B
import ./sync.bend as S

# LAWS checks each theorem at its declaration. Here the proofs compose
# those theorems on concrete protocol paths and arbitrary histories.

# An accepted METRICS header has both a bounded count and exact length.
def accepted_metrics(m: U32, +flags: U32, +aux: U32, +pb: U32,
    ok: {Puf.validate_header(m, 3, flags, aux, pb) == True{} : Bool}) ->
    {U32.is_le(aux, 1023) == True{} : Bool} &
    {U32.is_eq(pb, U32.add(16, U32.mul(aux, Puf.metric_stride(flags)))) == True{} : Bool}:
    +valid = Equal.trans(Bool, Bool.and(U32.is_le(aux, 1023),
        U32.is_eq(pb, U32.add(16, U32.mul(aux, Puf.metric_stride(flags))))),
        Puf.is_valid_payload(3, pb, aux, flags), True{},
        Equal.sym(Bool, Puf.is_valid_payload(3, pb, aux, flags),
            Bool.and(U32.is_le(aux, 1023),
                U32.is_eq(pb, U32.add(16, U32.mul(aux, Puf.metric_stride(flags))))),
            Laws.puf1_metrics_exact(pb, aux, flags)),
        Laws.puf1_validate_header_requires_payload(m, 3, flags, aux, pb, ok))
    +exact = U32.is_eq(pb, U32.add(16, U32.mul(aux, Puf.metric_stride(flags))))
    (Laws.bool_and_left(U32.is_le(aux, 1023), exact, valid),
        Laws.bool_and_right(U32.is_le(aux, 1023), exact, valid))

def extend_valid(samples: List<&2, Nat>, +b: Mip.MipBucket,
    +valid: {Mip.valid(b) == True{} : Bool}) ->
    {Mip.valid(Mip.extend(samples, b)) == True{} : Bool}:
    match samples:
        case Nil{}:
            valid
        case Con{+v, t}:
            extend_valid(t, Mip.merge_bucket(b, Mip.singleton(v)),
                Laws.mip_merge_preserves_valid(b, Mip.singleton(v), valid, Laws.mip_singleton_valid(v)))

def stream_bounds(+v: Nat, +samples: List<&2, Nat>) ->
    {Mip.valid(Mip.extend(samples, Mip.singleton(v))) == True{} : Bool} &
    {Nat.is_le(Mip.b_min(Mip.extend(samples, Mip.singleton(v))),
        Mip.b_max(Mip.extend(samples, Mip.singleton(v)))) == True{} : Bool}:
    +valid = extend_valid(samples, Mip.singleton(v), Laws.mip_singleton_valid(v))
    (valid, Laws.ordered(Mip.extend(samples, Mip.singleton(v)), valid))

def expired_cannot_mutate(role: Sec.Role, now: Nat, end: Nat, context: Bool,
    expired: {Nat.is_lt(now, end) == False{} : Bool}) ->
    {Sec.mutation(Sec.session(role, now, end), context) == False{} : Bool}:
    %Equal.sym(Sec.Role, Sec.session(role, now, end), Sec.RoleNone{},
        Laws.auth_session_expiry_denies(role, now, end, expired)) :
        {Sec.mutation(_, context) == False{} : Bool}
    {==}

def equal_tokens_cannot_mutate(+token: String, +given: String, context: Bool) ->
    {Sec.mutation(Sec.classify_role(token, token, given), context) == False{} : Bool}:
    %Equal.sym(Sec.Role, Sec.classify_role(token, token, given), Sec.RoleNone{},
        Laws.auth_distinct_roles_required(token, given)) :
        {Sec.mutation(_, context) == False{} : Bool}
    {==}

# Deletion followed by compaction preserves the entire ordered projection.
def compact_after_delete(+key: Nat, +j: J.Journal) ->
    {J.flatten(J.compact(J.delete(key, j))) == J.survivors(key, J.flatten(j)) : List<&2, J.Record>} &
    {J.contains(key, J.flatten(J.compact(J.delete(key, j)))) == False{} : Bool}:
    +conserved = Laws.journal_compact_conservation(J.delete(key, j))
    ordered = Equal.trans(List<&2, J.Record>, J.flatten(J.compact(J.delete(key, j))),
        J.flatten(J.delete(key, j)), J.survivors(key, J.flatten(j)), conserved,
        Laws.journal_delete_isolation(key, j))
    absent = Equal.trans(Bool, J.contains(key, J.flatten(J.compact(J.delete(key, j)))),
        J.contains(key, J.flatten(J.delete(key, j))), False{},
        Equal.cong(List<&2, J.Record>, Bool, rs => J.contains(key, rs),
            J.flatten(J.compact(J.delete(key, j))), J.flatten(J.delete(key, j)), conserved),
        Laws.journal_delete_exact(key, j))
    (ordered, absent)

# After acknowledgement, a verified snapshot and restore preserve the
# previous history and the newly acknowledged record, including duplicates.
def restore_acknowledged(+old: J.Generation, +r: J.Record, +ledger: List<&2, Nat>,
    live: J.Generation, +m: List<&2, Nat>, inspect: J.Generation -> B.Inventory,
    recheck: J.Generation -> B.Inventory,
    ok: {inspect(J.finish(J.stage_append(old, r, ledger), True{})) == B.Files{m} : B.Inventory},
    fresh: {recheck(J.finish(J.stage_append(old, r, ledger), True{})) == B.Files{m} : B.Inventory}) ->
    {J.history(B.restore(live, B.verify(B.create(J.finish(J.stage_append(old, r, ledger), True{}), m),
        inspect), recheck, B.Published{})) ==
        List.append(&2, J.Record, J.history(old), Con{r, Nil{}}) : List<&2, J.Record>}:
    +saved = J.finish(J.stage_append(old, r, ledger), True{})
    %Equal.sym(J.Generation, B.restore(live, B.verify(B.create(saved, m), inspect), recheck, B.Published{}),
        saved, Laws.backup_roundtrip_identity(live, saved, m, inspect, recheck, ok, fresh)) :
        {J.history(_) == List.append(&2, J.Record, J.history(old), Con{r, Nil{}}) : List<&2, J.Record>}
    Laws.journal_ack_implies_durable(old, r, ledger)

def saved_snapshot_survives_quota(store: B.BackupStore, g: J.Generation, m: List<&2, Nat>, quota: Nat) ->
    {B.has_verified(B.prune(B.save(store, B.Snap{g, m, B.Verified{}}), quota)) == True{} : Bool}:
    match store:
        case B.Store{xs}:
            Laws.prune_preserves_last_verified(B.Store{Con{B.Snap{g, m, B.Verified{}}, xs}}, quota)

# A restored cursor is safe immediately and after any finite event trace.
def run(events: List<&2, S.SyncEvent>, +s: S.SyncState) -> S.SyncState:
    match events:
        case Nil{}:
            s
        case Con{e, t}:
            run(t, S.step(s, e))

def trace_valid(events: List<&2, S.SyncEvent>, +s: S.SyncState, valid: {S.invariant(s) == True{} : Bool}) ->
    {S.invariant(run(events, s)) == True{} : Bool}:
    match events:
        case Nil{}:
            valid
        case Con{+e, t}:
            trace_valid(t, S.step(s, e), Laws.sync_invariant_preserved(s, e, valid))

def restored_trace(+s: S.SyncState, +g: Nat, +d: Nat, events: List<&2, S.SyncEvent>) ->
    {S.invariant(run(events, S.reconcile(s, g, d))) == True{} : Bool}:
    trace_valid(events, S.reconcile(s, g, d), Laws.sync_restore_reconcile_bound(s, g, d))
