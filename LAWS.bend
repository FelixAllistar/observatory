import Base
import ./puf1.bend as Puf
import ./mipmap.bend as Mip
import ./security.bend as Sec

# PUF1 Protocol Laws

law puf1_magic_exact_true:
    {Puf.is_valid_magic(826692944) == True{} : Bool}

law puf1_type_zero_invalid:
    {Puf.is_valid_type(0) == False{} : Bool}

law puf1_type_seven_invalid:
    {Puf.is_valid_type(7) == False{} : Bool}

law puf1_validate_header_requires_magic:
    for  m: U32
    for +t: U32
    for +fl: U32
    for +ax: U32
    for +pb: U32
    for  ok: {Puf.validate_header(m, t, fl, ax, pb) == True{} : Bool}
    {Puf.is_valid_magic(m) == True{} : Bool}

law puf1_validate_header_requires_type:
    for  m: U32
    for +t: U32
    for +fl: U32
    for +ax: U32
    for +pb: U32
    for  ok: {Puf.validate_header(m, t, fl, ax, pb) == True{} : Bool}
    {Puf.is_valid_type(t) == True{} : Bool}

law puf1_validate_header_requires_payload:
    for  m: U32
    for +t: U32
    for +fl: U32
    for +ax: U32
    for +pb: U32
    for  ok: {Puf.validate_header(m, t, fl, ax, pb) == True{} : Bool}
    {Puf.is_valid_payload(t, pb, ax, fl) == True{} : Bool}

law puf1_seq_gap_same_zero:
    for s: Nat
    {Puf.seq_gap_nat(s, s) == 0n : Nat}

law puf1_seq_gap_consecutive_zero:
    for s: Nat
    {Puf.seq_gap_nat(s, 1n+s) == 0n : Nat}

law puf1_seq_gap_drop_exact:
    for s: Nat
    for d: Nat
    {Puf.seq_gap_nat(s, Nat.add(s, 2n+d)) == 1n+d : Nat}

# Mipmap Pyramid Laws

law mip_singleton_min_le_max:
    for +v: Nat
    {Nat.is_le(Mip.b_min(Mip.singleton(v)), Mip.b_max(Mip.singleton(v))) == True{} : Bool}

law mip_singleton_count_one:
    for +v: Nat
    {Mip.b_count(Mip.singleton(v)) == 1n : Nat}

law mip_merge_count_add:
    for a: Mip.MipBucket
    for b: Mip.MipBucket
    {Mip.b_count(Mip.merge_bucket(a, b)) == Nat.add(Mip.b_count(a), Mip.b_count(b)) : Nat}

law mip_merge_sum_add:
    for a: Mip.MipBucket
    for b: Mip.MipBucket
    {Mip.b_sum(Mip.merge_bucket(a, b)) == Nat.add(Mip.b_sum(a), Mip.b_sum(b)) : Nat}

law mip_merge_min_le_l:
    for +a: Mip.MipBucket
    for +b: Mip.MipBucket
    {Nat.is_le(Mip.b_min(Mip.merge_bucket(a, b)), Mip.b_min(a)) == True{} : Bool}

law mip_merge_min_le_r:
    for +a: Mip.MipBucket
    for +b: Mip.MipBucket
    {Nat.is_le(Mip.b_min(Mip.merge_bucket(a, b)), Mip.b_min(b)) == True{} : Bool}

law mip_merge_max_ge_l:
    for +a: Mip.MipBucket
    for +b: Mip.MipBucket
    {Nat.is_ge(Mip.b_max(Mip.merge_bucket(a, b)), Mip.b_max(a)) == True{} : Bool}

law mip_merge_max_ge_r:
    for +a: Mip.MipBucket
    for +b: Mip.MipBucket
    {Nat.is_ge(Mip.b_max(Mip.merge_bucket(a, b)), Mip.b_max(b)) == True{} : Bool}

law mip_parent_double:
    for k: Nat
    {Mip.parent_index(Nat.double(k)) == k : Nat}

law mip_parent_double_succ:
    for k: Nat
    {Mip.parent_index(1n+Nat.double(k)) == k : Nat}

law mip_select_level_zero_when_fits:
    for +pts: Nat
    for +target: Nat
    for  fuel: Nat
    for  fits: {Nat.is_le(pts, target) == True{} : Bool}
    {Mip.select_level(pts, target, 1n+fuel) == 0n : Nat}

law mip_select_level_bounded:
    for +pts: Nat
    for +target: Nat
    for +fuel: Nat
    {Nat.is_le(Mip.select_level(pts, target, fuel), fuel) == True{} : Bool}

# Security Policy Laws

law sec_empty_path_rejected:
    {Sec.is_safe_rel_path("") == False{} : Bool}

law sec_leading_slash_rejected:
    for rest: String
    {Sec.is_safe_rel_path(SCon{Chr{47}, rest}) == False{} : Bool}

law sec_leading_backslash_rejected:
    for rest: String
    {Sec.is_safe_rel_path(SCon{Chr{92}, rest}) == False{} : Bool}

law sec_leading_nul_rejected:
    for rest: String
    {Sec.is_safe_rel_path(SCon{Chr{0}, rest}) == False{} : Bool}

law sec_dotdot_exact_rejected:
    {Sec.is_safe_rel_path("..") == False{} : Bool}

law sec_dotdot_prefix_rejected:
    for rest: String
    {Sec.is_safe_rel_path(SCon{Chr{46}, SCon{Chr{46}, SCon{Chr{47}, rest}}}) == False{} : Bool}

law sec_empty_root_denies:
    for +resolved: String
    {Sec.is_contained_root("", resolved) == False{} : Bool}

law sec_empty_allowlist_denies:
    for +cand: String
    {Sec.is_allowed_bin(Nil{}, cand) == False{} : Bool}

law sec_empty_bin_denied:
    for allow: List<&2, String>
    {Sec.is_allowed_bin(allow, "") == False{} : Bool}

law sec_none_never_read:
    {Sec.authorize(Sec.RoleNone{}, Sec.ActRead{}) == False{} : Bool}

law sec_none_never_admin:
    {Sec.authorize(Sec.RoleNone{}, Sec.ActAdmin{}) == False{} : Bool}

law sec_readonly_never_admin:
    {Sec.authorize(Sec.RoleRead{}, Sec.ActAdmin{}) == False{} : Bool}

law sec_readonly_can_read:
    {Sec.authorize(Sec.RoleRead{}, Sec.ActRead{}) == True{} : Bool}

law sec_admin_can_read:
    {Sec.authorize(Sec.RoleAdmin{}, Sec.ActRead{}) == True{} : Bool}

law sec_admin_can_admin:
    {Sec.authorize(Sec.RoleAdmin{}, Sec.ActAdmin{}) == True{} : Bool}

law sec_empty_tokens_deny:
    for +given: String
    {Sec.classify_role("", "", given) == Sec.RoleNone{} : Sec.Role}

law sec_readonly_role_never_admin:
    for role: Sec.Role
    for ok_r: {role == Sec.RoleRead{} : Sec.Role}
    {Sec.authorize(role, Sec.ActAdmin{}) == False{} : Bool}

law local_direct_admin:
    {Sec.local_admin(True{}, True{}, False{}, False{}) == True{} : Bool}

law remote_needs_auth:
    for enabled: Bool
    for proxy: Bool
    for required: Bool
    {Sec.local_admin(False{}, enabled, proxy, required) == False{} : Bool}

law proxied_needs_auth:
    for required: Bool
    {Sec.local_admin(True{}, True{}, True{}, required) == False{} : Bool}

law forced_needs_auth:
    {Sec.local_admin(True{}, True{}, False{}, True{}) == False{} : Bool}
