import Base
import ./LAWS.bend as Laws
import ./puf1.bend as Puf
import ./mipmap.bend as Mip
import ./security.bend as Sec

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

def Laws.puf1_magic_exact_true():
    {==}

def Laws.puf1_type_zero_invalid():
    {==}

def Laws.puf1_type_seven_invalid():
    {==}

def Laws.puf1_validate_header_requires_magic(m, t, fl, ax, pb, ok):
    bool_and_left(
        Puf.is_valid_magic(m),
        Bool.and(Puf.is_valid_type(t), Puf.is_valid_payload(t, pb, ax, fl)),
        ok)

def Laws.puf1_validate_header_requires_type(m, t, fl, ax, pb, ok):
    r = bool_and_right(
        Puf.is_valid_magic(m),
        Bool.and(Puf.is_valid_type(t), Puf.is_valid_payload(t, pb, ax, fl)),
        ok)
    bool_and_left(Puf.is_valid_type(t), Puf.is_valid_payload(t, pb, ax, fl), r)

def Laws.puf1_validate_header_requires_payload(m, t, fl, ax, pb, ok):
    r = bool_and_right(
        Puf.is_valid_magic(m),
        Bool.and(Puf.is_valid_type(t), Puf.is_valid_payload(t, pb, ax, fl)),
        ok)
    bool_and_right(Puf.is_valid_type(t), Puf.is_valid_payload(t, pb, ax, fl), r)

def Laws.puf1_seq_gap_same_zero(s):
    e = Equal.sym(Nat, Nat.sub(s, s), 0n, nat_sub_self(s))
    %e : {Nat.sub(_, 1n) == 0n : Nat}
    {==}

def Laws.puf1_seq_gap_consecutive_zero(s):
    e = Equal.sym(Nat, Nat.sub(1n+s, s), 1n, nat_sub_succ_self(s))
    %e : {Nat.sub(_, 1n) == 0n : Nat}
    {==}

def Laws.puf1_seq_gap_drop_exact(s, d):
    e = Equal.sym(Nat, Nat.sub(Nat.add(s, 2n+d), s), 2n+d, nat_add_sub_cancel(s, 2n+d))
    %e : {Nat.sub(_, 1n) == 1n+d : Nat}
    {==}

# Mipmap Proofs

def Laws.mip_singleton_min_le_max(v):
    nat_le_refl(v)

def Laws.mip_singleton_count_one(v):
    {==}

def Laws.mip_merge_count_add(a, b):
    match a b:
        case Mip.MipB{_, _, _, _} Mip.MipB{_, _, _, _}:
            {==}

def Laws.mip_merge_sum_add(a, b):
    match a b:
        case Mip.MipB{_, _, _, _} Mip.MipB{_, _, _, _}:
            {==}

def Laws.mip_merge_min_le_l(a, b):
    match a b:
        case Mip.MipB{amin, _, _, _} Mip.MipB{bmin, _, _, _}:
            nat_min_le_l(amin, bmin)

def Laws.mip_merge_min_le_r(a, b):
    match a b:
        case Mip.MipB{amin, _, _, _} Mip.MipB{bmin, _, _, _}:
            nat_min_le_r(amin, bmin)

def Laws.mip_merge_max_ge_l(a, b):
    match a b:
        case Mip.MipB{_, amax, _, _} Mip.MipB{_, bmax, _, _}:
            Nat.max_ge_l(amax, bmax)

def Laws.mip_merge_max_ge_r(a, b):
    match a b:
        case Mip.MipB{_, amax, _, _} Mip.MipB{_, bmax, _, _}:
            Nat.max_ge_r(amax, bmax)

def Laws.mip_parent_double(k):
    match k:
        case 0n:
            {==}
        case 1n+p:
            e = Equal.sym(Nat, Mip.half_nat(Nat.double(p)), p, Laws.mip_parent_double(p))
            %e : {1n+_ == 1n+p : Nat}
            {==}

def Laws.mip_parent_double_succ(k):
    match k:
        case 0n:
            {==}
        case 1n+p:
            e = Equal.sym(Nat, Mip.half_nat(1n+Nat.double(p)), p, Laws.mip_parent_double_succ(p))
            %e : {1n+_ == 1n+p : Nat}
            {==}

def Laws.mip_select_level_zero_when_fits(pts, target, fuel, fits):
    e = Equal.sym(Bool, Nat.is_le(pts, target), True{}, fits)
    %e :
        {Bool.pick(Nat, _, 0n, Mip.select_level.go(fuel,
            Mip.half_nat(pts), target, 1n)) == 0n : Nat}
    {==}

def Laws.mip_select_level_bounded(pts, target, fuel):
    select_level_go_bound(fuel, pts, target, 0n)

# Security Proofs

def Laws.sec_empty_path_rejected():
    {==}

def Laws.sec_leading_slash_rejected(rest):
    {==}

def Laws.sec_leading_backslash_rejected(rest):
    {==}

def Laws.sec_leading_nul_rejected(rest):
    {==}

def Laws.sec_dotdot_exact_rejected():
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

def Laws.sec_dotdot_prefix_rejected(rest):
    check_segments_fail(rest)

def Laws.sec_empty_root_denies(resolved):
    {==}

def bool_and_false_r(a: Bool) -> {Bool.and(a, False{}) == False{} : Bool}:
    match a:
        case True{}:
            {==}
        case False{}:
            {==}

def Laws.sec_empty_allowlist_denies(cand):
    match cand:
        case SNil{}:
            {==}
        case SCon{h, t}:
            bool_and_false_r(Bool.not(Sec.has_nul(SCon{h, t})))

def Laws.sec_empty_bin_denied(allow):
    {==}

def Laws.sec_none_never_read():
    {==}

def Laws.sec_none_never_admin():
    {==}

def Laws.sec_readonly_never_admin():
    {==}

def Laws.sec_readonly_can_read():
    {==}

def Laws.sec_admin_can_read():
    {==}

def Laws.sec_admin_can_admin():
    {==}

def Laws.sec_empty_tokens_deny(given):
    {==}

def Laws.sec_readonly_role_never_admin(role, ok_r):
    e = Equal.sym(Sec.Role, role, Sec.RoleRead{}, ok_r)
    %e : {Sec.authorize(_, Sec.ActAdmin{}) == False{} : Bool}
    {==}

def Laws.local_direct_admin():
    {==}

def Laws.remote_needs_auth(enabled, proxy, required):
    {==}

def Laws.proxied_needs_auth(required):
    {==}

def Laws.forced_needs_auth():
    {==}
