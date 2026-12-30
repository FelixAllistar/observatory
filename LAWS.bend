import Base
import ./puf1.bend as Puf
import ./mipmap.bend as Mip
import ./security.bend as Sec
import ./journal.bend as J
import ./backup.bend as B
import ./sync.bend as S

# Each declaration is paired with its constructive proof so this module
# can be checked on its own. PROOF imports it and composes the results
# across operations without introducing open claims or import cycles.

# Helpers

def bool_disc(x: Bool) -> Type:
    match x:
        case False{}:
            Unit
        case True{}:
            Empty

def absurd(-A: Type, e: Empty) -> A:
    match e:

def bool_absurd(e: {False{} == True{} : Bool}) -> Empty:
    %e : bool_disc(_)
    Unit{}

def bool_and_left(+a: Bool, +b: Bool, ok: {Bool.and(a, b) == True{} : Bool}) ->
    {a == True{} : Bool}:
    match a:
        case True{}:
            {==}
        case False{}:
            ok

def bool_and_right(+a: Bool, +b: Bool, ok: {Bool.and(a, b) == True{} : Bool}) ->
    {b == True{} : Bool}:
    match a:
        case True{}:
            ok
        case False{}:
            absurd({b == True{} : Bool}, bool_absurd(ok))

def nat_sub_self(s: Nat) -> {Nat.sub(s, s) == 0n : Nat}:
    match s:
        case 0n:
            {==}
        case 1n+p:
            nat_sub_self(p)

def nat_sub_succ_self(s: Nat) -> {Nat.sub(1n+s, s) == 1n : Nat}:
    match s:
        case 0n:
            {==}
        case 1n+p:
            nat_sub_succ_self(p)

def nat_add_sub_cancel(s: Nat, k: Nat) -> {Nat.sub(Nat.add(s, k), s) == k : Nat}:
    match s:
        case 0n:
            match k:
                case 0n:
                    {==}
                case 1n+kp:
                    {==}
        case 1n+p:
            nat_add_sub_cancel(p, k)

def nat_le_refl(+a: Nat) -> {Nat.is_le(a, a) == True{} : Bool}:
    match a:
        case 0n:
            {==}
        case 1n+p:
            nat_le_refl(p)

def nat_min_le_l(+a: Nat, +b: Nat) -> {Nat.is_le(Nat.min(a, b), a) == True{} : Bool}:
    match a b:
        case 0n 0n:
            {==}
        case 0n 1n+bp:
            {==}
        case 1n+ap 0n:
            {==}
        case 1n+ap 1n+bp:
            nat_min_le_l(ap, bp)

def nat_min_le_r(+a: Nat, +b: Nat) -> {Nat.is_le(Nat.min(a, b), b) == True{} : Bool}:
    match a b:
        case 0n 0n:
            {==}
        case 0n 1n+bp:
            {==}
        case 1n+ap 0n:
            {==}
        case 1n+ap 1n+bp:
            nat_min_le_r(ap, bp)

def nat_add_zero_r(a: Nat) -> {Nat.add(a, 0n) == a : Nat}:
    match a:
        case 0n:
            {==}
        case 1n+ap:
            e = nat_add_zero_r(ap)
            %e : {1n+Nat.add(ap, 0n) == 1n+_ : Nat}
            {==}

def nat_le_succ_r(+a: Nat, +b: Nat, le: {Nat.is_le(a, b) == True{} : Bool}) ->
    {Nat.is_le(a, 1n+b) == True{} : Bool}:
    match a b:
        case 0n _:
            {==}
        case 1n+ap 0n:
            absurd({Nat.is_le(1n+ap, 1n) == True{} : Bool}, bool_absurd(le))
        case 1n+ap 1n+bp:
            nat_le_succ_r(ap, bp, le)

def nat_add_succ_r(a: Nat, b: Nat) -> {Nat.add(a, 1n+b) == 1n+Nat.add(a, b) : Nat}:
    match a:
        case 0n:
            {==}
        case 1n+ap:
            e = nat_add_succ_r(ap, b)
            %e : {1n+Nat.add(ap, 1n+b) == 1n+_ : Nat}
            {==}

def nat_le_rewrite_r(+a: Nat, +b: Nat, +c: Nat, eq: {b == c : Nat},
    p: {Nat.is_le(a, c) == True{} : Bool}) -> {Nat.is_le(a, b) == True{} : Bool}:
    %Equal.sym(Nat, b, c, eq) : {Nat.is_le(a, _) == True{} : Bool}
    p

def nat_le_add_r(+a: Nat, +b: Nat, +c: Nat, le: {Nat.is_le(a, b) == True{} : Bool}) ->
    {Nat.is_le(a, Nat.add(b, c)) == True{} : Bool}:
    match c:
        case 0n:
            nat_le_rewrite_r(a, Nat.add(b, 0n), b, nat_add_zero_r(b), le)
        case 1n+cp:
            nat_le_rewrite_r(a, Nat.add(b, 1n+cp), 1n+Nat.add(b, cp), nat_add_succ_r(b, cp),
                nat_le_succ_r(a, Nat.add(b, cp), nat_le_add_r(a, b, cp, le)))

def bool_pick_bound(+cond: Bool, +a: Nat, +b: Nat, +m: Nat,
    ea: {Nat.is_le(a, m) == True{} : Bool},
    eb: {Nat.is_le(b, m) == True{} : Bool}) ->
    {Nat.is_le(Bool.pick(Nat, cond, a, b), m) == True{} : Bool}:
    match cond:
        case True{}:
            ea
        case False{}:
            eb

def select_level_go_bound(+fuel: Nat, +pts: Nat, +target: Nat, +level: Nat) ->
    {Nat.is_le(Mip.select_level.go(fuel, pts, target, level), Nat.add(level, fuel)) == True{} :
        Bool}:
    match fuel:
        case 0n:
            nat_le_rewrite_r(level, Nat.add(level, 0n), level, nat_add_zero_r(level),
                nat_le_refl(level))
        case 1n+fp:
            ea = nat_le_add_r(level, level, 1n+fp, nat_le_refl(level))
            ih = select_level_go_bound(fp, Mip.half_nat(pts), target, 1n+level)
            eb = nat_le_rewrite_r(
                Mip.select_level.go(fp, Mip.half_nat(pts), target, 1n+level),
                Nat.add(level, 1n+fp),
                1n+Nat.add(level, fp),
                nat_add_succ_r(level, fp),
                ih)
            bool_pick_bound(Nat.is_le(pts, target), level,
                Mip.select_level.go(fp, Mip.half_nat(pts), target, 1n+level),
                Nat.add(level, 1n+fp),
                ea,
                eb)

# PUF1 Proofs

law puf1_magic_exact_true:
    {Puf.is_valid_magic(826692944) == True{} : Bool}

def puf1_magic_exact_true():
    {==}

law puf1_type_zero_invalid:
    {Puf.is_valid_type(0) == False{} : Bool}

def puf1_type_zero_invalid():
    {==}

law puf1_type_seven_invalid:
    {Puf.is_valid_type(7) == False{} : Bool}

def puf1_type_seven_invalid():
    {==}

law puf1_validate_header_requires_magic:
    for  m: U32
    for +t: U32
    for +fl: U32
    for +ax: U32
    for +pb: U32
    for  ok: {Puf.validate_header(m, t, fl, ax, pb) == True{} : Bool}
    {Puf.is_valid_magic(m) == True{} : Bool}

def puf1_validate_header_requires_magic(m, t, fl, ax, pb, ok):
    bool_and_left(
        Puf.is_valid_magic(m),
        Bool.and(Puf.is_valid_type(t), Puf.is_valid_payload(t, pb, ax, fl)),
        ok)

law puf1_validate_header_requires_type:
    for  m: U32
    for +t: U32
    for +fl: U32
    for +ax: U32
    for +pb: U32
    for  ok: {Puf.validate_header(m, t, fl, ax, pb) == True{} : Bool}
    {Puf.is_valid_type(t) == True{} : Bool}

def puf1_validate_header_requires_type(m, t, fl, ax, pb, ok):
    r = bool_and_right(
        Puf.is_valid_magic(m),
        Bool.and(Puf.is_valid_type(t), Puf.is_valid_payload(t, pb, ax, fl)),
        ok)
    bool_and_left(Puf.is_valid_type(t), Puf.is_valid_payload(t, pb, ax, fl), r)

law puf1_validate_header_requires_payload:
    for  m: U32
    for +t: U32
    for +fl: U32
    for +ax: U32
    for +pb: U32
    for  ok: {Puf.validate_header(m, t, fl, ax, pb) == True{} : Bool}
    {Puf.is_valid_payload(t, pb, ax, fl) == True{} : Bool}

def puf1_validate_header_requires_payload(m, t, fl, ax, pb, ok):
    r = bool_and_right(
        Puf.is_valid_magic(m),
        Bool.and(Puf.is_valid_type(t), Puf.is_valid_payload(t, pb, ax, fl)),
        ok)
    bool_and_right(Puf.is_valid_type(t), Puf.is_valid_payload(t, pb, ax, fl), r)

law puf1_seq_gap_same_zero:
    for s: Nat
    {Puf.seq_gap_nat(s, s) == 0n : Nat}

def puf1_seq_gap_same_zero(s):
    e = Equal.sym(Nat, Nat.sub(s, s), 0n, nat_sub_self(s))
    %e : {Nat.sub(_, 1n) == 0n : Nat}
    {==}

law puf1_seq_gap_consecutive_zero:
    for s: Nat
    {Puf.seq_gap_nat(s, 1n+s) == 0n : Nat}

def puf1_seq_gap_consecutive_zero(s):
    e = Equal.sym(Nat, Nat.sub(1n+s, s), 1n, nat_sub_succ_self(s))
    %e : {Nat.sub(_, 1n) == 0n : Nat}
    {==}

law puf1_seq_gap_drop_exact:
    for s: Nat
    for d: Nat
    {Puf.seq_gap_nat(s, Nat.add(s, 2n+d)) == 1n+d : Nat}

def puf1_seq_gap_drop_exact(s, d):
    e = Equal.sym(Nat, Nat.sub(Nat.add(s, 2n+d), s), 2n+d, nat_add_sub_cancel(s, 2n+d))
    %e : {Nat.sub(_, 1n) == 1n+d : Nat}
    {==}

# Mipmap Proofs

law mip_singleton_min_le_max:
    for +v: Nat
    {Nat.is_le(Mip.b_min(Mip.singleton(v)), Mip.b_max(Mip.singleton(v))) == True{} : Bool}

def mip_singleton_min_le_max(v):
    nat_le_refl(v)

law mip_singleton_count_one:
    for +v: Nat
    {Mip.b_count(Mip.singleton(v)) == 1n : Nat}

def mip_singleton_count_one(v):
    {==}

law mip_merge_count_add:
    for a: Mip.MipBucket
    for b: Mip.MipBucket
    {Mip.b_count(Mip.merge_bucket(a, b)) == Nat.add(Mip.b_count(a), Mip.b_count(b)) : Nat}

def mip_merge_count_add(a, b):
    match a b:
        case Mip.MipB{_, _, _, _} Mip.MipB{_, _, _, _}:
            {==}

law mip_merge_sum_add:
    for a: Mip.MipBucket
    for b: Mip.MipBucket
    {Mip.b_sum(Mip.merge_bucket(a, b)) == Nat.add(Mip.b_sum(a), Mip.b_sum(b)) : Nat}

def mip_merge_sum_add(a, b):
    match a b:
        case Mip.MipB{_, _, _, _} Mip.MipB{_, _, _, _}:
            {==}

law mip_merge_min_le_l:
    for +a: Mip.MipBucket
    for +b: Mip.MipBucket
    {Nat.is_le(Mip.b_min(Mip.merge_bucket(a, b)), Mip.b_min(a)) == True{} : Bool}

def mip_merge_min_le_l(a, b):
    match a b:
        case Mip.MipB{amin, _, _, _} Mip.MipB{bmin, _, _, _}:
            nat_min_le_l(amin, bmin)

law mip_merge_min_le_r:
    for +a: Mip.MipBucket
    for +b: Mip.MipBucket
    {Nat.is_le(Mip.b_min(Mip.merge_bucket(a, b)), Mip.b_min(b)) == True{} : Bool}

def mip_merge_min_le_r(a, b):
    match a b:
        case Mip.MipB{amin, _, _, _} Mip.MipB{bmin, _, _, _}:
            nat_min_le_r(amin, bmin)

law mip_merge_max_ge_l:
    for +a: Mip.MipBucket
    for +b: Mip.MipBucket
    {Nat.is_ge(Mip.b_max(Mip.merge_bucket(a, b)), Mip.b_max(a)) == True{} : Bool}

def mip_merge_max_ge_l(a, b):
    match a b:
        case Mip.MipB{_, amax, _, _} Mip.MipB{_, bmax, _, _}:
            Nat.max_ge_l(amax, bmax)

law mip_merge_max_ge_r:
    for +a: Mip.MipBucket
    for +b: Mip.MipBucket
    {Nat.is_ge(Mip.b_max(Mip.merge_bucket(a, b)), Mip.b_max(b)) == True{} : Bool}

def mip_merge_max_ge_r(a, b):
    match a b:
        case Mip.MipB{_, amax, _, _} Mip.MipB{_, bmax, _, _}:
            Nat.max_ge_r(amax, bmax)

law mip_parent_double:
    for k: Nat
    {Mip.parent_index(Nat.double(k)) == k : Nat}

def mip_parent_double(k):
    match k:
        case 0n:
            {==}
        case 1n+p:
            e = Equal.sym(Nat, Mip.half_nat(Nat.double(p)), p, mip_parent_double(p))
            %e : {1n+_ == 1n+p : Nat}
            {==}

law mip_parent_double_succ:
    for k: Nat
    {Mip.parent_index(1n+Nat.double(k)) == k : Nat}

def mip_parent_double_succ(k):
    match k:
        case 0n:
            {==}
        case 1n+p:
            e = Equal.sym(Nat, Mip.half_nat(1n+Nat.double(p)), p, mip_parent_double_succ(p))
            %e : {1n+_ == 1n+p : Nat}
            {==}

law mip_select_level_zero_when_fits:
    for +pts: Nat
    for +target: Nat
    for  fuel: Nat
    for  fits: {Nat.is_le(pts, target) == True{} : Bool}
    {Mip.select_level(pts, target, 1n+fuel) == 0n : Nat}

def mip_select_level_zero_when_fits(pts, target, fuel, fits):
    e = Equal.sym(Bool, Nat.is_le(pts, target), True{}, fits)
    %e :
        {Bool.pick(Nat, _, 0n, Mip.select_level.go(fuel,
            Mip.half_nat(pts), target, 1n)) == 0n : Nat}
    {==}

law mip_select_level_bounded:
    for +pts: Nat
    for +target: Nat
    for +fuel: Nat
    {Nat.is_le(Mip.select_level(pts, target, fuel), fuel) == True{} : Bool}

def mip_select_level_bounded(pts, target, fuel):
    select_level_go_bound(fuel, pts, target, 0n)

# Security Proofs

law sec_empty_path_rejected:
    {Sec.is_safe_rel_path("") == False{} : Bool}

def sec_empty_path_rejected():
    {==}

law sec_dotdot_exact_rejected:
    {Sec.is_safe_rel_path("..") == False{} : Bool}

def sec_dotdot_exact_rejected():
    {==}

def bool_pick_same(b: Bool) ->
    {Bool.pick(Sec.SegState, b, Sec.StFail{}, Sec.StFail{}) == Sec.StFail{} : Sec.SegState}:
    match b:
        case True{}:
            {==}
        case False{}:
            {==}

def seg_next_fail(+x: U32) -> {Sec.seg_next(Sec.StFail{}, x) == Sec.StFail{} : Sec.SegState}:
    bool_pick_same(Sec.seg_is_bad_char(x))

def check_segments_fail(rest: String) -> {Sec.check_segments(rest, Sec.StFail{}) == False{} : Bool}:
    match rest:
        case SNil{}:
            {==}
        case SCon{Chr{+x}, t}:
            e = Equal.sym(Sec.SegState, Sec.seg_next(Sec.StFail{}, x), Sec.StFail{},
                seg_next_fail(x))
            %e : {Sec.check_segments(t, _) == False{} : Bool}
            check_segments_fail(t)

law sec_leading_slash_rejected:
    for rest: String
    {Sec.is_safe_rel_path(SCon{Chr{47}, rest}) == False{} : Bool}

def sec_leading_slash_rejected(rest):
    check_segments_fail(rest)

law sec_leading_backslash_rejected:
    for rest: String
    {Sec.is_safe_rel_path(SCon{Chr{92}, rest}) == False{} : Bool}

def sec_leading_backslash_rejected(rest):
    check_segments_fail(rest)

law sec_leading_nul_rejected:
    for rest: String
    {Sec.is_safe_rel_path(SCon{Chr{0}, rest}) == False{} : Bool}

def sec_leading_nul_rejected(rest):
    check_segments_fail(rest)

law sec_dotdot_prefix_rejected:
    for rest: String
    {Sec.is_safe_rel_path(SCon{Chr{46}, SCon{Chr{46}, SCon{Chr{47}, rest}}}) == False{} : Bool}

def sec_dotdot_prefix_rejected(rest):
    check_segments_fail(rest)

law sec_empty_root_denies:
    for +resolved: String
    {Sec.is_contained_root("", resolved) == False{} : Bool}

def sec_empty_root_denies(resolved):
    {==}

def bool_and_false_r(a: Bool) -> {Bool.and(a, False{}) == False{} : Bool}:
    match a:
        case True{}:
            {==}
        case False{}:
            {==}

law sec_empty_allowlist_denies:
    for +cand: String
    {Sec.is_allowed_bin(Nil{}, cand) == False{} : Bool}

def sec_empty_allowlist_denies(cand):
    match cand:
        case SNil{}:
            {==}
        case SCon{h, t}:
            bool_and_false_r(Bool.not(Sec.has_nul(SCon{h, t})))

law sec_empty_bin_denied:
    for allow: List<&2, String>
    {Sec.is_allowed_bin(allow, "") == False{} : Bool}

def sec_empty_bin_denied(allow):
    {==}

law sec_none_never_read:
    {Sec.authorize(Sec.RoleNone{}, Sec.ActRead{}) == False{} : Bool}

def sec_none_never_read():
    {==}

law sec_none_never_admin:
    {Sec.authorize(Sec.RoleNone{}, Sec.ActAdmin{}) == False{} : Bool}

def sec_none_never_admin():
    {==}

law sec_readonly_never_admin:
    {Sec.authorize(Sec.RoleRead{}, Sec.ActAdmin{}) == False{} : Bool}

def sec_readonly_never_admin():
    {==}

law sec_readonly_can_read:
    {Sec.authorize(Sec.RoleRead{}, Sec.ActRead{}) == True{} : Bool}

def sec_readonly_can_read():
    {==}

law sec_admin_can_read:
    {Sec.authorize(Sec.RoleAdmin{}, Sec.ActRead{}) == True{} : Bool}

def sec_admin_can_read():
    {==}

law sec_admin_can_admin:
    {Sec.authorize(Sec.RoleAdmin{}, Sec.ActAdmin{}) == True{} : Bool}

def sec_admin_can_admin():
    {==}

law sec_empty_tokens_deny:
    for +given: String
    {Sec.classify_role("", "", given) == Sec.RoleNone{} : Sec.Role}

def sec_empty_tokens_deny(given):
    match given:
        case SNil{}:
            {==}
        case SCon{_, _}:
            {==}

law sec_readonly_role_never_admin:
    for role: Sec.Role
    for ok_r: {role == Sec.RoleRead{} : Sec.Role}
    {Sec.authorize(role, Sec.ActAdmin{}) == False{} : Bool}

def sec_readonly_role_never_admin(role, ok_r):
    e = Equal.sym(Sec.Role, role, Sec.RoleRead{}, ok_r)
    %e : {Sec.authorize(_, Sec.ActAdmin{}) == False{} : Bool}
    {==}

law local_direct_admin:
    {Sec.local_admin(True{}, True{}, False{}, False{}) == True{} : Bool}

def local_direct_admin():
    {==}

law remote_needs_auth:
    for enabled: Bool
    for proxy: Bool
    for required: Bool
    {Sec.local_admin(False{}, enabled, proxy, required) == False{} : Bool}

def remote_needs_auth(enabled, proxy, required):
    {==}

law proxied_needs_auth:
    for required: Bool
    {Sec.local_admin(True{}, True{}, True{}, required) == False{} : Bool}

def proxied_needs_auth(required):
    {==}

law forced_needs_auth:
    {Sec.local_admin(True{}, True{}, False{}, True{}) == False{} : Bool}

def forced_needs_auth():
    {==}

# Wire limits and generation-aware sequence classification

law puf1_init_ceiling:
    for +a: U32
    for +f: U32
    {Puf.is_valid_payload(1, 262144, a, f) == True{} : Bool}

def puf1_init_ceiling(a, f):
    {==}

law puf1_init_oversize:
    for +a: U32
    for +f: U32
    {Puf.is_valid_payload(1, 262145, a, f) == False{} : Bool}

def puf1_init_oversize(a, f):
    {==}

law puf1_schema_ceiling:
    for +a: U32
    for +f: U32
    {Puf.is_valid_payload(2, 65536, a, f) == True{} : Bool}

def puf1_schema_ceiling(a, f):
    {==}

law puf1_schema_oversize:
    for +a: U32
    for +f: U32
    {Puf.is_valid_payload(2, 65537, a, f) == False{} : Bool}

def puf1_schema_oversize(a, f):
    {==}

law puf1_ckpt_ceiling:
    for +a: U32
    for +f: U32
    {Puf.is_valid_payload(4, 65536, a, f) == True{} : Bool}

def puf1_ckpt_ceiling(a, f):
    {==}

law puf1_ckpt_oversize:
    for +a: U32
    for +f: U32
    {Puf.is_valid_payload(4, 65537, a, f) == False{} : Bool}

def puf1_ckpt_oversize(a, f):
    {==}

law puf1_eval_ceiling:
    for +a: U32
    for +f: U32
    {Puf.is_valid_payload(5, 2097152, a, f) == True{} : Bool}

def puf1_eval_ceiling(a, f):
    {==}

law puf1_eval_oversize:
    for +a: U32
    for +f: U32
    {Puf.is_valid_payload(5, 2097153, a, f) == False{} : Bool}

def puf1_eval_oversize(a, f):
    {==}

law puf1_metrics_exact:
    for +pb: U32
    for +a: U32
    for +f: U32
    {Puf.is_valid_payload(3, pb, a, f) == Bool.and(U32.is_le(a, 1023), U32.is_eq(pb, U32.add(16, U32.mul(a, Puf.metric_stride(f))))) : Bool}

def puf1_metrics_exact(pb, a, f):
    {==}

law puf1_metrics_excess:
    for +pb: U32
    for +f: U32
    {Puf.is_valid_payload(3, pb, 1024, f) == False{} : Bool}

def puf1_metrics_excess(pb, f):
    {==}

law puf1_metrics_sparse_wide:
    {Puf.is_valid_payload(3, 10246, 1023, 3) == True{} : Bool}

def puf1_metrics_sparse_wide():
    {==}

law puf1_metrics_padding_rejected:
    {Puf.is_valid_payload(3, 21, 1, 0) == False{} : Bool}

def puf1_metrics_padding_rejected():
    {==}

law puf1_verified_restart:
    for +p: U32
    for +s: U32
    for same: Bool
    {Puf.classify_sequence(Puf.VerifiedChange{}, p, s, same) == Puf.Restart{} : Puf.Sequence}

def puf1_verified_restart(p, s, same):
    {==}

law puf1_unverified_conflict:
    for +p: U32
    for +s: U32
    for same: Bool
    {Puf.classify_sequence(Puf.UnverifiedChange{}, p, s, same) == Puf.Conflict{} : Puf.Sequence}

def puf1_unverified_conflict(p, s, same):
    {==}

law puf1_duplicate:
    {Puf.classify_sequence(Puf.SameGeneration{}, 7, 7, True{}) == Puf.Duplicate{} : Puf.Sequence}

def puf1_duplicate():
    {==}

law puf1_next:
    {Puf.classify_sequence(Puf.SameGeneration{}, 4294967294, 4294967295, False{}) == Puf.Next{} : Puf.Sequence}

def puf1_next():
    {==}

law puf1_gap:
    {Puf.classify_sequence(Puf.SameGeneration{}, 2, 7, False{}) == Puf.Gap{4} : Puf.Sequence}

def puf1_gap():
    {==}

law puf1_rollover:
    {Puf.classify_sequence(Puf.SameGeneration{}, 4294967295, 0, False{}) == Puf.Conflict{} : Puf.Sequence}

def puf1_rollover():
    {==}

# Path segments, authentication and execution policy

law sec_dot:
    {Sec.is_safe_rel_path(".") == False{} : Bool}

def sec_dot():
    {==}

law sec_trailing:
    {Sec.is_safe_rel_path("a/") == False{} : Bool}

def sec_trailing():
    {==}

law sec_empty_segment:
    {Sec.is_safe_rel_path("a//b") == False{} : Bool}

def sec_empty_segment():
    {==}

law sec_inner_dot:
    {Sec.is_safe_rel_path("a/./b") == False{} : Bool}

def sec_inner_dot():
    {==}

law sec_inner_parent:
    {Sec.is_safe_rel_path("a/../b") == False{} : Bool}

def sec_inner_parent():
    {==}

law sec_hidden:
    {Sec.is_safe_rel_path(".cache/.../x") == True{} : Bool}

def sec_hidden():
    {==}

law auth_missing_credentials_denied:
    for +r: String
    for +a: String
    {Sec.classify_role(r, a, "") == Sec.RoleNone{} : Sec.Role}

def auth_missing_credentials_denied(r, a):
    {==}

law auth_unknown_peer_untrusted:
    for on: Bool
    for proxy: Bool
    for required: Bool
    {Sec.local_override(Sec.Unknown{}, on, proxy, required) == False{} : Bool}

def auth_unknown_peer_untrusted(on, proxy, required):
    {==}

law auth_read_cannot_mutate:
    for ok: Bool
    {Sec.mutation(Sec.RoleRead{}, ok) == False{} : Bool}

def auth_read_cannot_mutate(ok):
    {==}

law mutation_requires_authorized_context:
    for role: Sec.Role
    for ok: Bool
    for accepted: {Sec.mutation(role, ok) == True{} : Bool}
    {ok == True{} : Bool}

def mutation_requires_authorized_context(role, ok, accepted):
    bool_and_right(Sec.authorize(role, Sec.ActAdmin{}), ok, accepted)

law mutation_requires_admin:
    for role: Sec.Role
    for ok: Bool
    for accepted: {Sec.mutation(role, ok) == True{} : Bool}
    {Sec.authorize(role, Sec.ActAdmin{}) == True{} : Bool}

def mutation_requires_admin(role, ok, accepted):
    bool_and_left(Sec.authorize(role, Sec.ActAdmin{}), ok, accepted)

law auth_session_expiry_denies:
    for role: Sec.Role
    for now: Nat
    for end: Nat
    for expired: {Nat.is_lt(now, end) == False{} : Bool}
    {Sec.session(role, now, end) == Sec.RoleNone{} : Sec.Role}

def auth_session_expiry_denies(role, now, end, expired):
    %Equal.sym(Bool, Nat.is_lt(now, end), False{}, expired) : {Bool.pick(Sec.Role, _, role, Sec.RoleNone{}) == Sec.RoleNone{} : Sec.Role}
    {==}

law command_requires_approved_identity:
    for allow: List<&2, String>
    for +path: String
    for +id: Nat
    for approved: Nat
    for args: List<&2, String>
    for bad: {Nat.is_eq(id, approved) == False{} : Bool}
    {Sec.command(allow, approved, Sec.Binary{path, id}, args) == Sec.Denied{} : Sec.Command}

def command_requires_approved_identity(allow, path, id, approved, args, bad):
    %Equal.sym(Bool, Nat.is_eq(id, approved), False{}, bad) :
        {Bool.pick(Sec.Command, Bool.and(_, Sec.is_allowed_bin(allow, path)),
            Sec.Execute{Sec.Binary{path, id}, args}, Sec.Denied{}) == Sec.Denied{} : Sec.Command}
    {==}

def bit_refl(+b: Bool) -> {Bool.cmp(b, b) == EQ{} : Cmp}:
    match b:
        case True{}:
            {==}
        case False{}:
            {==}

def word_refl(+n: Nat, +w: Word(n)) -> {Word.cmp(n, w, w) == EQ{} : Cmp}:
    match n:
        case 0n:
            {==}
        case 1n+p:
            match w:
                case WCon{+b, +t}:
                    %Equal.sym(Cmp, Word.cmp(p, t, t), EQ{}, word_refl(p, t)) :
                        {Word.cmp.fin(b, b, _) == EQ{} : Cmp}
                    bit_refl(b)

def str_refl(+s: String) -> {String.eq(s, s) == True{} : Bool}:
    match s:
        case SNil{}:
            {==}
        case SCon{Chr{U32{+w}}, +t}:
            %Equal.sym(Cmp, Word.cmp(32n, w, w), EQ{}, word_refl(32n, w)) :
                {String.eq.go(t, t, Cmp.is_eq(_)) == True{} : Bool}
            str_refl(t)

def deny_both(b: Bool) -> {Bool.pick(Sec.Role, b, Sec.RoleNone{}, Sec.RoleNone{}) == Sec.RoleNone{} : Sec.Role}:
    match b:
        case True{}:
            {==}
        case False{}:
            {==}

law auth_distinct_roles_required:
    for +token: String
    for +given: String
    {Sec.classify_role(token, token, given) == Sec.RoleNone{} : Sec.Role}

def auth_distinct_roles_required(token, given):
    %Equal.sym(Bool, String.eq(token, token), True{}, str_refl(token)) :
        {Bool.pick(Sec.Role, Sec.present(given),
            Bool.pick(Sec.Role, Bool.and(Bool.not(_), Bool.and(Sec.present(token), Sec.present(token))),
                Bool.pick(Sec.Role, Sec.token_match(token, given), Sec.RoleAdmin{},
                    Bool.pick(Sec.Role, Sec.token_match(token, given), Sec.RoleRead{}, Sec.RoleNone{})),
                Sec.RoleNone{}), Sec.RoleNone{}) == Sec.RoleNone{} : Sec.Role}
    deny_both(Sec.present(given))

law auth_missing_read:
    for +other: String
    for +given: String
    {Sec.classify_role("", other, given) == Sec.RoleNone{} : Sec.Role}

def auth_missing_read(other, given):
    match other given:
        case SNil{} SNil{}:
            {==}
        case SNil{} SCon{_, _}:
            {==}
        case SCon{_, _} SNil{}:
            {==}
        case SCon{_, _} SCon{_, _}:
            {==}

law auth_missing_admin:
    for +other: String
    for +given: String
    {Sec.classify_role(other, "", given) == Sec.RoleNone{} : Sec.Role}

def auth_missing_admin(other, given):
    match other given:
        case SNil{} SNil{}:
            {==}
        case SNil{} SCon{_, _}:
            {==}
        case SCon{_, _} SNil{}:
            {==}
        case SCon{_, _} SCon{_, _}:
            {==}

# Arithmetic for nonempty exact buckets
def le_trans(+x: Nat, +y: Nat, +z: Nat, a: {Nat.is_le(x, y) == True{} : Bool},
    b: {Nat.is_le(y, z) == True{} : Bool}) -> {Nat.is_le(x, z) == True{} : Bool}:
    match x y z:
        case 0n _ 0n:
            {==}
        case 0n _ 1n+k:
            {==}
        case 1n+i 0n _:
            absurd({Nat.is_le(1n+i, z) == True{} : Bool}, bool_absurd(a))
        case 1n+i 1n+j 0n:
            b
        case 1n+i 1n+j 1n+k:
            le_trans(i, j, k, a, b)

def le_shift(+y: Nat, +p: Nat, +q: Nat, b: {Nat.is_le(p, q) == True{} : Bool}) ->
    {Nat.is_le(p, Nat.add(y, q)) == True{} : Bool}:
    match y:
        case 0n:
            b
        case 1n+j:
            nat_le_succ_r(p, Nat.add(j, q), le_shift(j, p, q, b))

def le_add(+x: Nat, +y: Nat, +p: Nat, +q: Nat, a: {Nat.is_le(x, y) == True{} : Bool},
    b: {Nat.is_le(p, q) == True{} : Bool}) ->
    {Nat.is_le(Nat.add(x, p), Nat.add(y, q)) == True{} : Bool}:
    match x y:
        case 0n 0n:
            b
        case 0n 1n+j:
            nat_le_succ_r(p, Nat.add(j, q), le_shift(j, p, q, b))
        case 1n+i 0n:
            absurd({Nat.is_le(1n+Nat.add(i, p), q) == True{} : Bool}, bool_absurd(a))
        case 1n+i 1n+j:
            le_add(i, j, p, q, a, b)

def le_mul(+n: Nat, +x: Nat, +y: Nat, +a: {Nat.is_le(x, y) == True{} : Bool}) ->
    {Nat.is_le(Nat.mul(n, x), Nat.mul(n, y)) == True{} : Bool}:
    match n:
        case 0n:
            {==}
        case 1n+k:
            le_add(x, y, Nat.mul(k, x), Nat.mul(k, y), a, le_mul(k, x, y, a))

def add_assoc(+a: Nat, +b: Nat, +c: Nat) ->
    {Nat.add(Nat.add(a, b), c) == Nat.add(a, Nat.add(b, c)) : Nat}:
    match a:
        case 0n:
            {==}
        case 1n+i:
            %add_assoc(i, b, c) : {1n+Nat.add(Nat.add(i, b), c) == 1n+_ : Nat}
            {==}

def distribute(+n: Nat, +m: Nat, +x: Nat) ->
    {Nat.mul(Nat.add(n, m), x) == Nat.add(Nat.mul(n, x), Nat.mul(m, x)) : Nat}:
    match n:
        case 0n:
            {==}
        case 1n+k:
            %Equal.sym(Nat, Nat.mul(Nat.add(k, m), x), Nat.add(Nat.mul(k, x), Nat.mul(m, x)),
                distribute(k, m, x)) :
                {Nat.add(x, _) == Nat.add(Nat.add(x, Nat.mul(k, x)), Nat.mul(m, x)) : Nat}
            Equal.sym(Nat, Nat.add(Nat.add(x, Nat.mul(k, x)), Nat.mul(m, x)),
                Nat.add(x, Nat.add(Nat.mul(k, x), Nat.mul(m, x))),
                add_assoc(x, Nat.mul(k, x), Nat.mul(m, x)))

def le_max_l(+a: Nat, +b: Nat) -> {Nat.is_le(a, Nat.max(a, b)) == True{} : Bool}:
    match a b:
        case 0n 0n:
            {==}
        case 0n 1n+j:
            {==}
        case 1n+i 0n:
            nat_le_refl(i)
        case 1n+i 1n+j:
            le_max_l(i, j)

def le_max_r(+a: Nat, +b: Nat) -> {Nat.is_le(b, Nat.max(a, b)) == True{} : Bool}:
    match a b:
        case 0n _:
            nat_le_refl(b)
        case 1n+i 0n:
            {==}
        case 1n+i 1n+j:
            le_max_r(i, j)

def both(+a: Bool, +b: Bool, x: {a == True{} : Bool}, y: {b == True{} : Bool}) ->
    {Bool.and(a, b) == True{} : Bool}:
    %Equal.sym(Bool, a, True{}, x) : {Bool.and(_, b) == True{} : Bool}
    y

def lower_bound(+n: Nat, +m: Nat, +x: Nat, +s: Nat, +t: Nat,
    a: {Nat.is_le(Nat.mul(n, x), s) == True{} : Bool},
    b: {Nat.is_le(Nat.mul(m, x), t) == True{} : Bool}) ->
    {Nat.is_le(Nat.mul(Nat.add(n, m), x), Nat.add(s, t)) == True{} : Bool}:
    %Equal.sym(Nat, Nat.mul(Nat.add(n, m), x), Nat.add(Nat.mul(n, x), Nat.mul(m, x)),
        distribute(n, m, x)) : {Nat.is_le(_, Nat.add(s, t)) == True{} : Bool}
    le_add(Nat.mul(n, x), s, Nat.mul(m, x), t, a, b)

def upper_bound(+n: Nat, +m: Nat, +x: Nat, +s: Nat, +t: Nat,
    a: {Nat.is_le(s, Nat.mul(n, x)) == True{} : Bool},
    b: {Nat.is_le(t, Nat.mul(m, x)) == True{} : Bool}) ->
    {Nat.is_le(Nat.add(s, t), Nat.mul(Nat.add(n, m), x)) == True{} : Bool}:
    nat_le_rewrite_r(Nat.add(s, t), Nat.mul(Nat.add(n, m), x),
        Nat.add(Nat.mul(n, x), Nat.mul(m, x)), distribute(n, m, x),
        le_add(s, Nat.mul(n, x), t, Nat.mul(m, x), a, b))

law mip_singleton_valid:
    for +v: Nat
    {Mip.valid(Mip.singleton(v)) == True{} : Bool}

def mip_singleton_valid(v):
    %Equal.sym(Nat, Nat.add(v, 0n), v, nat_add_zero_r(v)) :
        {Bool.and(Nat.is_le(_, v), Nat.is_le(v, _)) == True{} : Bool}
    both(Nat.is_le(v, v), Nat.is_le(v, v), nat_le_refl(v), nat_le_refl(v))

law mip_merge_preserves_valid:
    for +a: Mip.MipBucket
    for +b: Mip.MipBucket
    for +va: {Mip.valid(a) == True{} : Bool}
    for vb: {Mip.valid(b) == True{} : Bool}
    {Mip.valid(Mip.merge_bucket(a, b)) == True{} : Bool}

def mip_merge_preserves_valid(a, b, va, vb):
    match a b:
        case Mip.MipB{+i, +j, +s, +n} Mip.MipB{+k, +l, +t, +m}:
            +bounds_a = bool_and_right(Nat.is_le(1n, n), Bool.and(Nat.is_le(Nat.mul(n, i), s),
                Nat.is_le(s, Nat.mul(n, j))), va)
            +bounds_b = bool_and_right(Nat.is_le(1n, m), Bool.and(Nat.is_le(Nat.mul(m, k), t),
                Nat.is_le(t, Nat.mul(m, l))), vb)
            lo_a = bool_and_left(Nat.is_le(Nat.mul(n, i), s), Nat.is_le(s, Nat.mul(n, j)), bounds_a)
            hi_a = bool_and_right(Nat.is_le(Nat.mul(n, i), s), Nat.is_le(s, Nat.mul(n, j)), bounds_a)
            lo_b = bool_and_left(Nat.is_le(Nat.mul(m, k), t), Nat.is_le(t, Nat.mul(m, l)), bounds_b)
            hi_b = bool_and_right(Nat.is_le(Nat.mul(m, k), t), Nat.is_le(t, Nat.mul(m, l)), bounds_b)
            nonempty = bool_and_left(Nat.is_le(1n, n), Bool.and(Nat.is_le(Nat.mul(n, i), s),
                Nat.is_le(s, Nat.mul(n, j))), va)
            +mn = Nat.min(i, k)
            +mx = Nat.max(j, l)
            low = lower_bound(n, m, mn, s, t,
                le_trans(Nat.mul(n, mn), Nat.mul(n, i), s, le_mul(n, mn, i, nat_min_le_l(i, k)), lo_a),
                le_trans(Nat.mul(m, mn), Nat.mul(m, k), t, le_mul(m, mn, k, nat_min_le_r(i, k)), lo_b))
            high = upper_bound(n, m, mx, s, t,
                le_trans(s, Nat.mul(n, j), Nat.mul(n, mx), hi_a, le_mul(n, j, mx, le_max_l(j, l))),
                le_trans(t, Nat.mul(m, l), Nat.mul(m, mx), hi_b, le_mul(m, l, mx, le_max_r(j, l))))
            +lb = Nat.is_le(Nat.mul(Nat.add(n, m), mn), Nat.add(s, t))
            +ub = Nat.is_le(Nat.add(s, t), Nat.mul(Nat.add(n, m), mx))
            both(Nat.is_le(1n, Nat.add(n, m)), Bool.and(lb, ub),
                nat_le_add_r(1n, n, m, nonempty), both(lb, ub, low, high))

def no_cycle(+x: Nat, p: {Nat.is_le(1n+x, x) == True{} : Bool}) -> Empty:
    match x:
        case 0n:
            bool_absurd(p)
        case 1n+k:
            no_cycle(k, p)

def total(+x: Nat, +y: Nat, reject: {Nat.is_le(1n+y, x) == True{} : Bool} -> Empty) ->
    {Nat.is_le(x, y) == True{} : Bool}:
    match x y:
        case 0n 0n:
            {==}
        case 0n 1n+j:
            {==}
        case 1n+i 0n:
            absurd({False{} == True{} : Bool}, reject(nat_min_le_r(0n, i)))
        case 1n+i 1n+j:
            total(i, j, reject)

def strict_mul(+k: Nat, +y: Nat, +x: Nat, +p: {Nat.is_le(1n+y, x) == True{} : Bool}) ->
    {Nat.is_le(1n+Nat.mul(1n+k, y), Nat.mul(1n+k, x)) == True{} : Bool}:
    le_add(1n+y, x, Nat.mul(k, y), Nat.mul(k, x), p, le_mul(k, y, x,
        le_trans(y, 1n+y, x, nat_le_succ_r(y, y, nat_le_refl(y)), p)))

def ordered(+a: Mip.MipBucket, +v: {Mip.valid(a) == True{} : Bool}) ->
    {Nat.is_le(Mip.b_min(a), Mip.b_max(a)) == True{} : Bool}:
    match a:
        case Mip.MipB{+x, +y, _, 0n}:
            absurd({Nat.is_le(x, y) == True{} : Bool}, bool_absurd(v))
        case Mip.MipB{+x, +y, +s, 1n+k}:
            +lo = Nat.mul(1n+k, x)
            +hi = Nat.mul(1n+k, y)
            +bounds = bool_and_right(Nat.is_le(1n, 1n+k), Bool.and(Nat.is_le(lo, s), Nat.is_le(s, hi)), v)
            lr = le_trans(lo, s, hi, bool_and_left(Nat.is_le(lo, s), Nat.is_le(s, hi), bounds),
                bool_and_right(Nat.is_le(lo, s), Nat.is_le(s, hi), bounds))
            total(x, y, p => no_cycle(hi, le_trans(1n+hi, lo, hi, strict_mul(k, y, x, p), lr)))

law mip_merge_min_le_max:
    for +a: Mip.MipBucket
    for +b: Mip.MipBucket
    for +va: {Mip.valid(a) == True{} : Bool}
    for vb: {Mip.valid(b) == True{} : Bool}
    {Nat.is_le(Mip.b_min(Mip.merge_bucket(a, b)), Mip.b_max(Mip.merge_bucket(a, b))) == True{} : Bool}

def mip_merge_min_le_max(a, b, va, vb):
    ordered(Mip.merge_bucket(a, b), mip_merge_preserves_valid(a, b, va, vb))

# Ordered PTJ2 journal operations

def append_assoc(+a: List<&2, J.Record>, +b: List<&2, J.Record>, +c: List<&2, J.Record>) ->
    {List.append(&2, J.Record, a, List.append(&2, J.Record, b, c)) ==
        List.append(&2, J.Record, List.append(&2, J.Record, a, b), c) : List<&2, J.Record>}:
    match a:
        case Nil{}:
            {==}
        case Con{h, t}:
            %append_assoc(t, b, c) :
                {Con{h, List.append(&2, J.Record, t, List.append(&2, J.Record, b, c))} ==
                    Con{h, _} : List<&2, J.Record>}
            {==}

def append_empty(+rs: List<&2, J.Record>) ->
    {List.append(&2, J.Record, rs, Nil{}) == rs : List<&2, J.Record>}:
    match rs:
        case Nil{}:
            {==}
        case Con{h, t}:
            %append_empty(t) :
                {Con{h, List.append(&2, J.Record, t, Nil{})} == Con{h, _} : List<&2, J.Record>}
            {==}

def filter_cons(+hit: Bool, +r: J.Record, +a: List<&2, J.Record>, +b: List<&2, J.Record>) ->
    {List.append(&2, J.Record, J.retain(hit, r, a), b) ==
        J.retain(hit, r, List.append(&2, J.Record, a, b)) : List<&2, J.Record>}:
    match hit:
        case True{}:
            {==}
        case False{}:
            {==}

def filter_append(+key: Nat, +a: List<&2, J.Record>, +b: List<&2, J.Record>) ->
    {List.append(&2, J.Record, J.survivors(key, a), J.survivors(key, b)) ==
        J.survivors(key, List.append(&2, J.Record, a, b)) : List<&2, J.Record>}:
    match a:
        case Nil{}:
            {==}
        case Con{+r, +t}:
            %filter_append(key, t, b) :
                {List.append(&2, J.Record, J.survivors(key, Con{r, t}), J.survivors(key, b)) ==
                    J.retain(J.targets(key, r), r, _) : List<&2, J.Record>}
            filter_cons(J.targets(key, r), r, J.survivors(key, t), J.survivors(key, b))

law journal_append_conservation:
    for +j: J.Journal
    for +r: J.Record
    {J.flatten(J.append(j, r)) == List.append(&2, J.Record, J.flatten(j), Con{r, Nil{}}) : List<&2, J.Record>}

def journal_append_conservation(j, r):
    match j:
        case J.End{}:
            {==}
        case J.Segment{+rs, +t}:
            %Equal.sym(List<&2, J.Record>, J.flatten(J.append(t, r)),
                List.append(&2, J.Record, J.flatten(t), Con{r, Nil{}}), journal_append_conservation(t, r)) :
                {List.append(&2, J.Record, rs, _) == List.append(&2, J.Record,
                    List.append(&2, J.Record, rs, J.flatten(t)), Con{r, Nil{}}) : List<&2, J.Record>}
            append_assoc(rs, J.flatten(t), Con{r, Nil{}})

law journal_failed_append_preserves_commit:
    for +live: J.Generation
    for r: J.Record
    for ledger: List<&2, Nat>
    {J.finish(J.stage_append(live, r, ledger), False{}) == live : J.Generation}

def journal_failed_append_preserves_commit(live, r, ledger):
    match live:
        case J.Gen{_, _, _, _}:
            {==}

law journal_compact_conservation:
    for +j: J.Journal
    {J.flatten(J.compact(j)) == J.flatten(j) : List<&2, J.Record>}

def journal_compact_conservation(j):
    append_empty(J.flatten(j))

law journal_delete_isolation:
    for +key: Nat
    for +j: J.Journal
    {J.flatten(J.delete(key, j)) == J.survivors(key, J.flatten(j)) : List<&2, J.Record>}

def journal_delete_isolation(key, j):
    match j:
        case J.End{}:
            {==}
        case J.Segment{+rs, +t}:
            %Equal.sym(List<&2, J.Record>, J.flatten(J.delete(key, t)), J.survivors(key, J.flatten(t)),
                journal_delete_isolation(key, t)) :
                {List.append(&2, J.Record, J.survivors(key, rs), _) ==
                    J.survivors(key, List.append(&2, J.Record, rs, J.flatten(t))) : List<&2, J.Record>}
            filter_append(key, rs, J.flatten(t))

def nat_eq_self(+n: Nat) -> {Nat.is_eq(n, n) == True{} : Bool}:
    match n:
        case 0n:
            {==}
        case 1n+k:
            nat_eq_self(k)

law journal_torn_tail_prefix:
    for +prefix: J.Journal
    for +pos: Nat
    for bytes: List<&2, Word(8n)>
    {J.recover(J.Scanned{prefix, pos, pos, J.PartialFrame{}, bytes}) == J.IncompleteTail{prefix} : J.RecoveryResult}

def journal_torn_tail_prefix(prefix, pos, bytes):
    %Equal.sym(Bool, Nat.is_eq(pos, pos), True{}, nat_eq_self(pos)) :
        {J.decide(prefix, pos, bytes, _, J.PartialFrame{}) == J.IncompleteTail{prefix} : J.RecoveryResult}
    {==}

law journal_corrupt_never_zero:
    for prefix: J.Journal
    for +pos: Nat
    for bound: Nat
    for tail: J.Suffix
    for +bytes: List<&2, Word(8n)>
    for damaged: {Nat.is_eq(pos, bound) == False{} : Bool}
    {J.recover(J.Scanned{prefix, pos, bound, tail, bytes}) == J.Corrupt{pos, bytes} : J.RecoveryResult}

def journal_corrupt_never_zero(prefix, pos, bound, tail, bytes, damaged):
    %Equal.sym(Bool, Nat.is_eq(pos, bound), False{}, damaged) :
        {J.decide(prefix, pos, bytes, _, tail) == J.Corrupt{pos, bytes} : J.RecoveryResult}
    {==}

law journal_crash_atomic:
    for +old: J.Generation
    for +new: J.Generation
    {J.crash(J.Staged{old, new}) == old : J.Generation} &
    {J.crash(J.publish(J.Staged{old, new})) == new : J.Generation}

def journal_crash_atomic(old, new):
    ({==}, {==})

def exclude_step(+key: Nat, +r: J.Record, +rs: List<&2, J.Record>, hit: Bool,
    e: {J.targets(key, r) == hit : Bool}, ih: {J.contains(key, rs) == False{} : Bool}) ->
    {J.contains(key, J.retain(hit, r, rs)) == False{} : Bool}:
    match hit:
        case True{}:
            ih
        case False{}:
            %Equal.sym(Bool, J.targets(key, r), False{}, e) :
                {Bool.or(_, J.contains(key, rs)) == False{} : Bool}
            ih

def excluded(+key: Nat, +rs: List<&2, J.Record>) ->
    {J.contains(key, J.survivors(key, rs)) == False{} : Bool}:
    match rs:
        case Nil{}:
            {==}
        case Con{+r, +t}:
            exclude_step(key, r, J.survivors(key, t), J.targets(key, r), {==}, excluded(key, t))

def twice_step(+key: Nat, +r: J.Record, +rs: List<&2, J.Record>, +hit: Bool,
    e: {J.targets(key, r) == hit : Bool},
    ih: {J.survivors(key, rs) == rs : List<&2, J.Record>}) ->
    {J.survivors(key, J.retain(hit, r, rs)) == J.retain(hit, r, rs) : List<&2, J.Record>}:
    match hit:
        case True{}:
            ih
        case False{}:
            %Equal.sym(Bool, J.targets(key, r), False{}, e) :
                {J.retain(_, r, J.survivors(key, rs)) == Con{r, rs} : List<&2, J.Record>}
            %ih : {Con{r, J.survivors(key, rs)} == Con{r, _} : List<&2, J.Record>}
            {==}

def filter_twice(+key: Nat, +rs: List<&2, J.Record>) ->
    {J.survivors(key, J.survivors(key, rs)) == J.survivors(key, rs) : List<&2, J.Record>}:
    match rs:
        case Nil{}:
            {==}
        case Con{+r, +t}:
            twice_step(key, r, J.survivors(key, t), J.targets(key, r), {==}, filter_twice(key, t))

law journal_delete_exact:
    for +key: Nat
    for +j: J.Journal
    {J.contains(key, J.flatten(J.delete(key, j))) == False{} : Bool}

def journal_delete_exact(key, j):
    %Equal.sym(List<&2, J.Record>, J.flatten(J.delete(key, j)), J.survivors(key, J.flatten(j)),
        journal_delete_isolation(key, j)) : {J.contains(key, _) == False{} : Bool}
    excluded(key, J.flatten(j))

law journal_delete_idempotent:
    for +key: Nat
    for +j: J.Journal
    {J.delete(key, J.delete(key, j)) == J.delete(key, j) : J.Journal}

def journal_delete_idempotent(key, j):
    match j:
        case J.End{}:
            {==}
        case J.Segment{+rs, +t}:
            %journal_delete_idempotent(key, t) :
                {J.Segment{J.survivors(key, J.survivors(key, rs)), J.delete(key, J.delete(key, t))} ==
                    J.Segment{J.survivors(key, rs), _} : J.Journal}
            %filter_twice(key, rs) :
                {J.Segment{J.survivors(key, J.survivors(key, rs)), J.delete(key, J.delete(key, t))} ==
                    J.Segment{_, J.delete(key, J.delete(key, t))} : J.Journal}
            {==}

# Backup, staged restore and retention

def exact_self(+m: List<&2, Nat>) -> {B.exact(m, m) == True{} : Bool}:
    match m:
        case Nil{}:
            {==}
        case Con{+h, +t}:
            both(Nat.is_eq(h, h), B.exact(t, t), nat_eq_self(h), exact_self(t))

def manifest_ok(+m: List<&2, Nat>, actual: B.Inventory, ok: {actual == B.Files{m} : B.Inventory}) ->
    {B.check(m, actual) == B.Verified{} : B.VerifyStatus}:
    %Equal.sym(B.Inventory, actual, B.Files{m}, ok) : {B.check(m, _) == B.Verified{} : B.VerifyStatus}
    %Equal.sym(Bool, B.exact(m, m), True{}, exact_self(m)) :
        {Bool.pick(B.VerifyStatus, _, B.Verified{}, B.Rejected{}) == B.Verified{} : B.VerifyStatus}
    {==}

def switch_before(+live: J.Generation, g: J.Generation, phase: B.RestorePhase, status: B.VerifyStatus,
    pre: {B.precommit(phase) == True{} : Bool}) ->
    {J.crash(B.switch(phase, status, J.Staged{live, g})) == live : J.Generation}:
    match phase:
        case B.Idle{}:
            {==}
        case B.Checking{}:
            {==}
        case B.Staging{}:
            {==}
        case B.RestoreReady{}:
            {==}
        case B.Published{}:
            absurd({J.crash(B.switch(B.Published{}, status, J.Staged{live, g})) == live : J.Generation},
                bool_absurd(pre))

def switch_complete(+live: J.Generation, +g: J.Generation, +phase: B.RestorePhase, +status: B.VerifyStatus) ->
    {J.crash(B.switch(phase, status, J.Staged{live, g})) == live : J.Generation} |
    {J.crash(B.switch(phase, status, J.Staged{live, g})) == g : J.Generation}:
    match phase status:
        case B.Idle{} _:
            Inl{{==}}
        case B.Checking{} _:
            Inl{{==}}
        case B.Staging{} _:
            Inl{{==}}
        case B.RestoreReady{} _:
            Inl{{==}}
        case B.Published{} B.Verified{}:
            Inr{{==}}
        case B.Published{} B.Unverified{}:
            Inl{{==}}
        case B.Published{} B.Rejected{}:
            Inl{{==}}

def retain_good(+xs: List<&2, B.Snapshot>, n: Nat) ->
    {B.has_good(B.retain(xs, n)) == B.has_good(xs) : Bool}:
    match xs n:
        case Nil{} _:
            {==}
        case Con{B.Snap{_, _, B.Verified{}}, _} 0n:
            {==}
        case Con{B.Snap{_, _, B.Verified{}}, _} 1n+k:
            {==}
        case Con{B.Snap{_, _, B.Unverified{}}, t} 0n:
            retain_good(t, 0n)
        case Con{B.Snap{_, _, B.Rejected{}}, t} 0n:
            retain_good(t, 0n)
        case Con{B.Snap{_, _, B.Unverified{}}, t} 1n+k:
            retain_good(t, k)
        case Con{B.Snap{_, _, B.Rejected{}}, t} 1n+k:
            retain_good(t, k)

law backup_roundtrip_identity:
    for +live: J.Generation
    for +g: J.Generation
    for +m: List<&2, Nat>
    for inspect: J.Generation -> B.Inventory
    for recheck: J.Generation -> B.Inventory
    for ok: {inspect(g) == B.Files{m} : B.Inventory}
    for fresh: {recheck(g) == B.Files{m} : B.Inventory}
    {B.restore(live, B.verify(B.create(g, m), inspect), recheck, B.Published{}) == g : J.Generation}

def backup_roundtrip_identity(live, g, m, inspect, recheck, ok, fresh):
    verified = manifest_ok(m, inspect(g), ok)
    %Equal.sym(B.VerifyStatus, B.check(m, inspect(g)), B.Verified{}, verified) :
        {B.restore(live, B.Snap{g, m, _}, recheck, B.Published{}) == g : J.Generation}
    %Equal.sym(B.VerifyStatus, B.check(m, recheck(g)), B.Verified{}, manifest_ok(m, recheck(g), fresh)) :
        {J.crash(B.switch(B.Published{}, _, J.Staged{live, g})) == g : J.Generation}
    {==}

law backup_unverified_cannot_restore:
    for +live: J.Generation
    for +g: J.Generation
    for +m: List<&2, Nat>
    for inspect: J.Generation -> B.Inventory
    for recheck: J.Generation -> B.Inventory
    for +phase: B.RestorePhase
    {B.restore(live, B.Snap{g, m, B.Unverified{}}, inspect, phase) == live : J.Generation} &
    {B.restore(live, B.Snap{g, m, B.Rejected{}}, recheck, phase) == live : J.Generation}

def backup_unverified_cannot_restore(live, g, m, inspect, recheck, phase):
    ({==}, {==})

law backup_missing_file_rejected:
    for g: J.Generation
    for m: List<&2, Nat>
    for +store: B.BackupStore
    {B.save(store, B.verify(B.create(g, m), x => B.Unreadable{})) == store : B.BackupStore}

def backup_missing_file_rejected(g, m, store):
    match store:
        case B.Store{_}:
            {==}

law restore_precommit_failure_preserves_live:
    for +live: J.Generation
    for s: B.Snapshot
    for inspect: J.Generation -> B.Inventory
    for phase: B.RestorePhase
    for pre: {B.precommit(phase) == True{} : Bool}
    {B.restore(live, s, inspect, phase) == live : J.Generation}

def restore_precommit_failure_preserves_live(live, s, inspect, phase, pre):
    match s:
        case B.Snap{g, m, B.Unverified{}}:
            {==}
        case B.Snap{g, m, B.Rejected{}}:
            {==}
        case B.Snap{+g, m, B.Verified{}}:
            switch_before(live, g, phase, B.check(m, inspect(g)), pre)

law restore_crash_selects_complete:
    for +live: J.Generation
    for +g: J.Generation
    for +m: List<&2, Nat>
    for inspect: J.Generation -> B.Inventory
    for status: B.VerifyStatus
    for phase: B.RestorePhase
    {B.restore(live, B.Snap{g, m, status}, inspect, phase) == live : J.Generation} |
    {B.restore(live, B.Snap{g, m, status}, inspect, phase) == g : J.Generation}

def restore_crash_selects_complete(live, g, m, inspect, status, phase):
    match status:
        case B.Unverified{}:
            Inl{{==}}
        case B.Rejected{}:
            Inl{{==}}
        case B.Verified{}:
            switch_complete(live, g, phase, B.check(m, inspect(g)))

law prune_preserves_last_verified:
    for +store: B.BackupStore
    for n: Nat
    {B.has_verified(B.prune(store, n)) == B.has_verified(store) : Bool}

def prune_preserves_last_verified(store, n):
    match store:
        case B.Store{xs}:
            retain_good(xs, n)

# SSH sync and reconciliation

def ack_necessary(+s: S.SyncState, +y: Nat, +ok: Bool,
    advanced: {Nat.is_le(1n+S.local_off(s), S.local_off(S.commit(s, y, ok))) == True{} : Bool}) ->
    {ok == True{} : Bool}:
    match ok:
        case True{}:
            {==}
        case False{}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), advanced))

def reset_never_advances(+s: S.SyncState, g: Nat, change: Bool,
    advanced: {Nat.is_le(1n+S.local_off(s), S.local_off(S.replace(s, g, change))) == True{} : Bool}) ->
    {False{} == True{} : Bool}:
    match change:
        case True{}:
            advanced
        case False{}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), advanced))

def matched_forward(+s: S.SyncState, p: S.Pending, +y: Nat,
    ok: {S.match_range(s, p, y) == True{} : Bool}) ->
    {Nat.is_le(1n+S.local_off(s), y) == True{} : Bool}:
    match p:
        case S.NoRange{}:
            absurd({Nat.is_le(1n+S.local_off(s), y) == True{} : Bool}, bool_absurd(ok))
        case S.Await{+g, +x, z}:
            a = bool_and_right(Nat.is_eq(z, y), S.contiguous(s, g, x, y), ok)
            b = bool_and_right(Nat.is_eq(S.gen(s), g),
                Bool.and(Nat.is_eq(S.local_off(s), x), Nat.is_le(1n+S.local_off(s), y)), a)
            bool_and_right(Nat.is_eq(S.local_off(s), x), Nat.is_le(1n+S.local_off(s), y), b)

def commit_mono(+s: S.SyncState, +y: Nat, +ok: Bool,
    guard: {S.matching_ack(s, S.Ack{y}) == ok : Bool}) ->
    {Nat.is_le(S.local_off(s), S.local_off(S.commit(s, y, ok))) == True{} : Bool}:
    match ok:
        case False{}:
            nat_le_refl(S.local_off(s))
        case True{}:
            le_trans(S.local_off(s), 1n+S.local_off(s), y,
                nat_le_succ_r(S.local_off(s), S.local_off(s), nat_le_refl(S.local_off(s))),
                matched_forward(s, S.pending(s), y, guard))

def replace_mono(+s: S.SyncState, +g: Nat, +change: Bool,
    guard: {S.restart(s, S.VerifiedRestart{g}) == change : Bool},
    same: {Nat.is_eq(S.gen(s), S.gen(S.replace(s, g, change))) == True{} : Bool}) ->
    {Nat.is_le(S.local_off(s), S.local_off(S.replace(s, g, change))) == True{} : Bool}:
    match change:
        case False{}:
            nat_le_refl(S.local_off(s))
        case True{}:
            clash = Equal.trans(Bool, False{}, Bool.not(Nat.is_eq(S.gen(s), g)), True{},
                Equal.cong(Bool, Bool, b => Bool.not(b), True{}, Nat.is_eq(S.gen(s), g),
                    Equal.sym(Bool, Nat.is_eq(S.gen(s), g), True{}, same)), guard)
            absurd({Nat.is_le(S.local_off(s), 0n) == True{} : Bool}, bool_absurd(clash))

def commit_valid(+s: S.SyncState, +y: Nat, ok: Bool, valid: {S.invariant(s) == True{} : Bool}) ->
    {S.invariant(S.commit(s, y, ok)) == True{} : Bool}:
    match ok:
        case True{}:
            le_max_r(S.durable_off(s), y)
        case False{}:
            valid

def replace_valid(+s: S.SyncState, g: Nat, change: Bool, valid: {S.invariant(s) == True{} : Bool}) ->
    {S.invariant(S.replace(s, g, change)) == True{} : Bool}:
    match change:
        case True{}:
            {==}
        case False{}:
            valid

law sync_ack_before_advance:
    for +s: S.SyncState
    for +e: S.SyncEvent
    for advanced: {Nat.is_le(1n+S.local_off(s), S.local_off(S.step(s, e))) == True{} : Bool}
    {S.matching_ack(s, e) == True{} : Bool}

def sync_ack_before_advance(s, e, advanced):
    match e:
        case S.Fetch{_, _, _}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), advanced))
        case S.FetchPartial{}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), advanced))
        case S.TransportDrop{}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), advanced))
        case S.Reject{}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), advanced))
        case S.UnverifiedRestart{_}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), advanced))
        case S.Ack{+y}:
            ack_necessary(s, y, S.matching_ack(s, S.Ack{y}), advanced)
        case S.VerifiedRestart{+g}:
            reset_never_advances(s, g, S.restart(s, S.VerifiedRestart{g}), advanced)

law sync_partial_preserves_offset:
    for +s: S.SyncState
    {S.local_off(S.step(s, S.FetchPartial{})) == S.local_off(s) : Nat}

def sync_partial_preserves_offset(s):
    {==}

law sync_drop_preserves_offset:
    for +s: S.SyncState
    {S.local_off(S.step(s, S.TransportDrop{})) == S.local_off(s) : Nat}

def sync_drop_preserves_offset(s):
    {==}

law sync_reject_preserves_offset:
    for +s: S.SyncState
    {S.local_off(S.step(s, S.Reject{})) == S.local_off(s) : Nat}

def sync_reject_preserves_offset(s):
    {==}

law sync_offset_monotone_same_gen:
    for +s: S.SyncState
    for +e: S.SyncEvent
    for same: {Nat.is_eq(S.gen(s), S.gen(S.step(s, e))) == True{} : Bool}
    {Nat.is_le(S.local_off(s), S.local_off(S.step(s, e))) == True{} : Bool}

def sync_offset_monotone_same_gen(s, e, same):
    match e:
        case S.Fetch{_, _, _}:
            nat_le_refl(S.local_off(s))
        case S.FetchPartial{}:
            nat_le_refl(S.local_off(s))
        case S.TransportDrop{}:
            nat_le_refl(S.local_off(s))
        case S.Reject{}:
            nat_le_refl(S.local_off(s))
        case S.UnverifiedRestart{_}:
            nat_le_refl(S.local_off(s))
        case S.Ack{+y}:
            commit_mono(s, y, S.matching_ack(s, S.Ack{y}), {==})
        case S.VerifiedRestart{+g}:
            replace_mono(s, g, S.restart(s, S.VerifiedRestart{g}), {==}, same)

law sync_invariant_preserved:
    for +s: S.SyncState
    for +e: S.SyncEvent
    for valid: {S.invariant(s) == True{} : Bool}
    {S.invariant(S.step(s, e)) == True{} : Bool}

def sync_invariant_preserved(s, e, valid):
    match e:
        case S.Fetch{_, _, _}:
            valid
        case S.FetchPartial{}:
            valid
        case S.TransportDrop{}:
            valid
        case S.Reject{}:
            valid
        case S.UnverifiedRestart{_}:
            valid
        case S.Ack{+y}:
            commit_valid(s, y, S.matching_ack(s, S.Ack{y}), valid)
        case S.VerifiedRestart{+g}:
            replace_valid(s, g, S.restart(s, S.VerifiedRestart{g}), valid)

law sync_restore_reconcile_bound:
    for +s: S.SyncState
    for +g: Nat
    for +d: Nat
    {Nat.is_le(S.local_off(S.reconcile(s, g, d)), d) == True{} : Bool}

def sync_restore_reconcile_bound(s, g, d):
    bool_pick_bound(Nat.is_eq(S.gen(s), g), Nat.min(S.local_off(s), d), 0n, d,
        nat_min_le_r(S.local_off(s), d), nat_min_le_r(0n, d))

def restart_needed(+s: S.SyncState, g: Nat, +change: Bool,
    back: {Nat.is_le(1n+S.local_off(S.replace(s, g, change)), S.local_off(s)) == True{} : Bool}) ->
    {change == True{} : Bool}:
    match change:
        case True{}:
            {==}
        case False{}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), back))

def nat_eq_sound(+a: Nat, +b: Nat, eq: {Nat.is_eq(a, b) == True{} : Bool}) -> {a == b : Nat}:
    match a b:
        case 0n 0n:
            {==}
        case 0n 1n+j:
            absurd({0n == 1n+j : Nat}, bool_absurd(eq))
        case 1n+i 0n:
            absurd({1n+i == 0n : Nat}, bool_absurd(eq))
        case 1n+i 1n+j:
            %nat_eq_sound(i, j, eq) : {1n+i == 1n+_ : Nat}
            {==}

def matched_pending(+s: S.SyncState, +p: S.Pending, +y: Nat,
    +ok: {S.match_range(s, p, y) == True{} : Bool}) ->
    {p == S.Await{S.gen(s), S.local_off(s), y} : S.Pending}:
    match p:
        case S.NoRange{}:
            absurd({S.NoRange{} == S.Await{S.gen(s), S.local_off(s), y} : S.Pending}, bool_absurd(ok))
        case S.Await{+g, +x, +z}:
            +a = bool_and_right(Nat.is_eq(z, y), S.contiguous(s, g, x, y), ok)
            +b = Bool.and(Nat.is_eq(S.local_off(s), x), Nat.is_le(1n+S.local_off(s), y))
            eg = nat_eq_sound(S.gen(s), g, bool_and_left(Nat.is_eq(S.gen(s), g), b, a))
            ex = nat_eq_sound(S.local_off(s), x, bool_and_left(Nat.is_eq(S.local_off(s), x),
                Nat.is_le(1n+S.local_off(s), y), bool_and_right(Nat.is_eq(S.gen(s), g), b, a)))
            ey = nat_eq_sound(z, y, bool_and_left(Nat.is_eq(z, y), S.contiguous(s, g, x, y), ok))
            %eg : {S.Await{_, x, z} == S.Await{S.gen(s), S.local_off(s), y} : S.Pending}
            %ex : {S.Await{S.gen(s), _, z} == S.Await{S.gen(s), S.local_off(s), y} : S.Pending}
            %ey : {S.Await{S.gen(s), S.local_off(s), z} == S.Await{S.gen(s), S.local_off(s), _} : S.Pending}
            {==}

def accepted_end(+s: S.SyncState, +y: Nat, ok: {S.matching_ack(s, S.Ack{y}) == True{} : Bool}) ->
    {S.local_off(S.step(s, S.Ack{y})) == y : Nat}:
    %Equal.sym(Bool, S.matching_ack(s, S.Ack{y}), True{}, ok) :
        {S.local_off(S.commit(s, y, _)) == y : Nat}
    {==}

def duplicate(+s: S.SyncState, +y: Nat, +ok: Bool) ->
    {S.step(S.commit(s, y, ok), S.Ack{y}) == S.commit(s, y, ok) : S.SyncState}:
    match ok:
        case True{}:
            {==}
        case False{}:
            {==}

law sync_restart_requires_new_gen:
    for +s: S.SyncState
    for +e: S.SyncEvent
    for back: {Nat.is_le(1n+S.local_off(S.step(s, e)), S.local_off(s)) == True{} : Bool}
    {S.restart(s, e) == True{} : Bool}

def sync_restart_requires_new_gen(s, e, back):
    match e:
        case S.Fetch{_, _, _}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), back))
        case S.FetchPartial{}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), back))
        case S.TransportDrop{}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), back))
        case S.Reject{}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), back))
        case S.UnverifiedRestart{_}:
            absurd({False{} == True{} : Bool}, no_cycle(S.local_off(s), back))
        case S.Ack{+y}:
            +next = S.local_off(S.step(s, S.Ack{y}))
            mono = commit_mono(s, y, S.matching_ack(s, S.Ack{y}), {==})
            absurd({False{} == True{} : Bool},
                no_cycle(next, le_trans(1n+next, S.local_off(s), next, back, mono)))
        case S.VerifiedRestart{+g}:
            restart_needed(s, g, S.restart(s, S.VerifiedRestart{g}), back)

law sync_no_skip:
    for +s: S.SyncState
    for +y: Nat
    for advance: {Nat.is_le(1n+S.local_off(s), S.local_off(S.step(s, S.Ack{y}))) == True{} : Bool}
    {S.pending(s) == S.Await{S.gen(s), S.local_off(s), y} : S.Pending} &
    {S.local_off(S.step(s, S.Ack{y})) == y : Nat}

def sync_no_skip(s, y, advance):
    +ok = sync_ack_before_advance(s, S.Ack{y}, advance)
    (matched_pending(s, S.pending(s), y, ok), accepted_end(s, y, ok))

law sync_duplicate_idempotent:
    for +s: S.SyncState
    for +y: Nat
    {S.step(S.step(s, S.Ack{y}), S.Ack{y}) == S.step(s, S.Ack{y}) : S.SyncState}

def sync_duplicate_idempotent(s, y):
    duplicate(s, y, S.matching_ack(s, S.Ack{y}))

law sync_matching_ack_commits:
    for +s: S.SyncState
    for +y: Nat
    for ok: {S.matching_ack(s, S.Ack{y}) == True{} : Bool}
    {S.step(s, S.Ack{y}) == S.Cursor{S.gen(s), y, Nat.max(S.durable_off(s), y), S.NoRange{}} : S.SyncState}

def sync_matching_ack_commits(s, y, ok):
    %Equal.sym(Bool, S.matching_ack(s, S.Ack{y}), True{}, ok) :
        {S.commit(s, y, _) == S.Cursor{S.gen(s), y, Nat.max(S.durable_off(s), y), S.NoRange{}} : S.SyncState}
    {==}

law sync_unverified_preserves:
    for +s: S.SyncState
    for g: Nat
    {S.step(s, S.UnverifiedRestart{g}) == s : S.SyncState}

def sync_unverified_preserves(s, g):
    {==}

law sync_same_identity_preserves:
    for +s: S.SyncState
    {S.step(s, S.VerifiedRestart{S.gen(s)}) == s : S.SyncState}

def sync_same_identity_preserves(s):
    %Equal.sym(Bool, Nat.is_eq(S.gen(s), S.gen(s)), True{}, nat_eq_self(S.gen(s))) :
        {S.replace(s, S.gen(s), Bool.not(_)) == s : S.SyncState}
    {==}

law sync_verified_new_identity_resets:
    for +s: S.SyncState
    for +g: Nat
    for fresh: {Nat.is_eq(S.gen(s), g) == False{} : Bool}
    {S.step(s, S.VerifiedRestart{g}) == S.Cursor{g, 0n, 0n, S.NoRange{}} : S.SyncState}

def sync_verified_new_identity_resets(s, g, fresh):
    %Equal.sym(Bool, Nat.is_eq(S.gen(s), g), False{}, fresh) :
        {S.replace(s, g, Bool.not(_)) == S.Cursor{g, 0n, 0n, S.NoRange{}} : S.SyncState}
    {==}

# Recovery and verification boundaries

def bad_frame(j: J.Journal, +pos: Nat, +bytes: List<&2, Word(8n)>, boundary: Bool) ->
    {J.decide(j, pos, bytes, boundary, J.BadFrame{}) == J.Corrupt{pos, bytes} : J.RecoveryResult}:
    match boundary:
        case True{}:
            {==}
        case False{}:
            {==}

law journal_bad_frame_preserves_bytes:
    for j: J.Journal
    for +pos: Nat
    for bound: Nat
    for +bytes: List<&2, Word(8n)>
    {J.recover(J.Scanned{j, pos, bound, J.BadFrame{}, bytes}) == J.Corrupt{pos, bytes} : J.RecoveryResult}

def journal_bad_frame_preserves_bytes(j, pos, bound, bytes):
    bad_frame(j, pos, bytes, Nat.is_eq(pos, bound))

law journal_ack_implies_durable:
    for +live: J.Generation
    for +r: J.Record
    for ledger: List<&2, Nat>
    {J.history(J.finish(J.stage_append(live, r, ledger), True{})) ==
        List.append(&2, J.Record, J.history(live), Con{r, Nil{}}) : List<&2, J.Record>}

def journal_ack_implies_durable(live, r, ledger):
    match live:
        case J.Gen{_, j, _, _}:
            journal_append_conservation(j, r)

law journal_missing_explicit:
    {J.recover(J.Absent{}) == J.Missing{} : J.RecoveryResult}

def journal_missing_explicit():
    {==}

law backup_inventory_bijection:
    for +a: List<&2, Nat>
    for +b: List<&2, Nat>
    for +ok: {B.exact(a, b) == True{} : Bool}
    {a == b : List<&2, Nat>}

def backup_inventory_bijection(a, b, ok):
    match a b:
        case Nil{} Nil{}:
            {==}
        case Nil{} Con{h, t}:
            absurd({Nil{} == Con{h, t} : List<&2, Nat>}, bool_absurd(ok))
        case Con{h, t} Nil{}:
            absurd({Con{h, t} == Nil{} : List<&2, Nat>}, bool_absurd(ok))
        case Con{+x, +xs} Con{+y, +ys}:
            first = nat_eq_sound(x, y, bool_and_left(Nat.is_eq(x, y), B.exact(xs, ys), ok))
            rest = backup_inventory_bijection(xs, ys,
                bool_and_right(Nat.is_eq(x, y), B.exact(xs, ys), ok))
            %first : {Con{x, xs} == Con{_, ys} : List<&2, Nat>}
            %rest : {Con{x, xs} == Con{x, _} : List<&2, Nat>}
            {==}

law backup_unverified_cannot_publish:
    for +store: B.BackupStore
    for +g: J.Generation
    for +m: List<&2, Nat>
    {B.save(store, B.create(g, m)) == store : B.BackupStore} &
    {B.save(store, B.Snap{g, m, B.Rejected{}}) == store : B.BackupStore}

def backup_unverified_cannot_publish(store, g, m):
    match store:
        case B.Store{_}:
            ({==}, {==})

law restore_failed_recheck_preserves_live:
    for +live: J.Generation
    for +g: J.Generation
    for +m: List<&2, Nat>
    for inspect: J.Generation -> B.Inventory
    for bad: {B.check(m, inspect(g)) == B.Rejected{} : B.VerifyStatus}
    {B.restore(live, B.Snap{g, m, B.Verified{}}, inspect, B.Published{}) == live : J.Generation}

def restore_failed_recheck_preserves_live(live, g, m, inspect, bad):
    %Equal.sym(B.VerifyStatus, B.check(m, inspect(g)), B.Rejected{}, bad) :
        {J.crash(B.switch(B.Published{}, _, J.Staged{live, g})) == live : J.Generation}
    {==}

law auth_required_disables_local_override:
    for peer: Sec.Peer
    for enabled: Bool
    for proxy: Bool
    {Sec.local_override(peer, enabled, proxy, True{}) == False{} : Bool}

def auth_required_disables_local_override(peer, enabled, proxy):
    match peer enabled proxy:
        case Sec.Unknown{} _ _:
            {==}
        case Sec.Loopback{} False{} _:
            {==}
        case Sec.Loopback{} True{} True{}:
            {==}
        case Sec.Loopback{} True{} False{}:
            {==}
        case Sec.Remote{} _ _:
            {==}

law command_preserves_argument_boundaries:
    for allow: List<&2, String>
    for +path: String
    for +id: Nat
    for +args: List<&2, String>
    for ok: {Sec.is_allowed_bin(allow, path) == True{} : Bool}
    {Sec.command(allow, id, Sec.Binary{path, id}, args) == Sec.Execute{Sec.Binary{path, id}, args} : Sec.Command}

def command_preserves_argument_boundaries(allow, path, id, args, ok):
    %Equal.sym(Bool, Nat.is_eq(id, id), True{}, nat_eq_self(id)) :
        {Bool.pick(Sec.Command, Bool.and(_, Sec.is_allowed_bin(allow, path)),
            Sec.Execute{Sec.Binary{path, id}, args}, Sec.Denied{}) == Sec.Execute{Sec.Binary{path, id}, args} : Sec.Command}
    %Equal.sym(Bool, Sec.is_allowed_bin(allow, path), True{}, ok) :
        {Bool.pick(Sec.Command, _, Sec.Execute{Sec.Binary{path, id}, args}, Sec.Denied{}) ==
            Sec.Execute{Sec.Binary{path, id}, args} : Sec.Command}
    {==}

# Delivery and retry

def no_successor(+x: Nat) -> {Nat.is_le(1n+x, x) == False{} : Bool}:
    match x:
        case 0n:
            {==}
        case 1n+k:
            no_successor(k)

def and_false(a: Bool, b: Bool, fail: {b == False{} : Bool}) ->
    {Bool.and(a, b) == False{} : Bool}:
    match a:
        case False{}:
            {==}
        case True{}:
            fail

law sync_fetch_ack:
    for +g: Nat
    for +x: Nat
    for +d: Nat
    for +y: Nat
    for forward: {Nat.is_le(1n+x, y) == True{} : Bool}
    {S.step(S.step(S.Cursor{g, x, d, S.NoRange{}}, S.Fetch{g, x, y}), S.Ack{y}) ==
        S.Cursor{g, y, Nat.max(d, y), S.NoRange{}} : S.SyncState}

def sync_fetch_ack(g, x, d, y, forward):
    +valid = both(Nat.is_eq(g, g), Bool.and(Nat.is_eq(x, x), Nat.is_le(1n+x, y)),
        nat_eq_self(g), both(Nat.is_eq(x, x), Nat.is_le(1n+x, y), nat_eq_self(x), forward))
    %Equal.sym(Bool, S.contiguous(S.Cursor{g, x, d, S.NoRange{}}, g, x, y), True{}, valid) :
        {S.step(S.Cursor{g, x, d, Bool.pick(S.Pending, _, S.Await{g, x, y}, S.NoRange{})}, S.Ack{y}) ==
            S.Cursor{g, y, Nat.max(d, y), S.NoRange{}} : S.SyncState}
    sync_matching_ack_commits(S.Cursor{g, x, d, S.Await{g, x, y}}, y,
        both(Nat.is_eq(y, y), S.contiguous(S.Cursor{g, x, d, S.Await{g, x, y}}, g, x, y),
            nat_eq_self(y), valid))

law sync_duplicate_range_idempotent:
    for +g: Nat
    for +x: Nat
    for +d: Nat
    for +y: Nat
    {S.step(S.step(S.Cursor{g, y, d, S.NoRange{}}, S.Fetch{g, x, y}), S.Ack{y}) ==
        S.Cursor{g, y, d, S.NoRange{}} : S.SyncState}

def sync_duplicate_range_idempotent(g, x, d, y):
    +state : S.SyncState = S.Cursor{g, y, d, S.NoRange{}}
    +guard = S.contiguous(state, g, x, y)
    fail = and_false(Nat.is_eq(g, g), Bool.and(Nat.is_eq(y, x), Nat.is_le(1n+y, y)),
        and_false(Nat.is_eq(y, x), Nat.is_le(1n+y, y), no_successor(y)))
    %Equal.sym(Bool, guard, False{}, fail) :
        {S.step(S.Cursor{g, y, d, Bool.pick(S.Pending, _, S.Await{g, x, y}, S.NoRange{})}, S.Ack{y}) ==
            state : S.SyncState}
    {==}

law sync_mismatched_ack_preserves:
    for +s: S.SyncState
    for +y: Nat
    for bad: {S.matching_ack(s, S.Ack{y}) == False{} : Bool}
    {S.local_off(S.step(s, S.Ack{y})) == S.local_off(s) : Nat}

def sync_mismatched_ack_preserves(s, y, bad):
    %Equal.sym(Bool, S.matching_ack(s, S.Ack{y}), False{}, bad) :
        {S.local_off(S.commit(s, y, _)) == S.local_off(s) : Nat}
    {==}
