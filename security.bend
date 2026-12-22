import Base

# Pure security policy rules:
# 1. Directory sandboxing for checkpoint_dir (no NUL, no leading /, no \, no .. segments).
# 2. Strict eval-binary allowlist (exact match, empty allowlist denies all).
# 3. Separate RoleNone / RoleRead / RoleAdmin token authorization.

type Role is Data:
    RoleNone{}
    RoleRead{}
    RoleAdmin{}

type Action is Data:
    ActRead{}
    ActAdmin{}

def is_slash(c: Char) -> Bool:
    match c:
        case Chr{+x}:
            Bool.or(U32.is_eq(x, 47), U32.is_eq(x, 92))

def is_nul(c: Char) -> Bool:
    match c:
        case Chr{x}:
            U32.is_eq(x, 0)

def is_dot(c: Char) -> Bool:
    match c:
        case Chr{x}:
            U32.is_eq(x, 46)

def has_nul(s: String) -> Bool:
    match s:
        case SNil{}:
            False{}
        case SCon{h, t}:
            Bool.or(is_nul(h), has_nul(t))

def has_backslash(s: String) -> Bool:
    match s:
        case SNil{}:
            False{}
        case SCon{Chr{x}, t}:
            Bool.or(U32.is_eq(x, 92), has_backslash(t))

# Segment state machine for single-pass structural path validation.
# Rejects NUL byte (0), backslash (92), and any path segment equal to "..".
type SegState is Data:
    StStart{}
    StDot1{}
    StDot2{}
    StBody{}
    StFail{}

def seg_is_sep(+x: U32) -> Bool:
    U32.is_eq(x, 47)

def seg_is_bad_char(+x: U32) -> Bool:
    Bool.or(U32.is_eq(x, 0), U32.is_eq(x, 92))

def seg_next.step(st: SegState, +x: U32) -> SegState:
    match st:
        case StStart{}:
            Bool.pick(SegState, U32.is_eq(x, 47), StStart{},
                Bool.pick(SegState, U32.is_eq(x, 46), StDot1{}, StBody{}))
        case StDot1{}:
            Bool.pick(SegState, U32.is_eq(x, 47), StStart{},
                Bool.pick(SegState, U32.is_eq(x, 46), StDot2{}, StBody{}))
        case StDot2{}:
            Bool.pick(SegState, U32.is_eq(x, 47), StFail{}, StBody{})
        case StBody{}:
            Bool.pick(SegState, U32.is_eq(x, 47), StStart{}, StBody{})
        case StFail{}:
            StFail{}

def seg_next(st: SegState, +x: U32) -> SegState:
    Bool.pick(SegState, seg_is_bad_char(x), StFail{}, seg_next.step(st, x))

def seg_accept(st: SegState) -> Bool:
    match st:
        case StStart{}:
            True{}
        case StDot1{}:
            True{}
        case StDot2{}:
            False{}
        case StBody{}:
            True{}
        case StFail{}:
            False{}

def check_segments(s: String, st: SegState) -> Bool:
    match s:
        case SNil{}:
            seg_accept(st)
        case SCon{Chr{x}, t}:
            check_segments(t, seg_next(st, x))

def is_safe_rel_path.check(h: Char, t: String, bad: Bool) -> Bool:
    match bad:
        case True{}:
            False{}
        case False{}:
            check_segments(SCon{h, t}, StStart{})

def is_safe_rel_path(s: String) -> Bool:
    match s:
        case SNil{}:
            False{}
        case SCon{h, t}:
            match h:
                case Chr{+x}:
                    is_safe_rel_path.check(Chr{x}, t, Bool.or(seg_is_sep(x), seg_is_bad_char(x)))

# Strict containment: resolved path equals root, or starts with root followed by '/'.
def is_contained_go(root: String, resolved: String) -> Bool:
    match root resolved:
        case SNil{} SNil{}:
            True{}
        case SNil{} SCon{Chr{x}, _}:
            U32.is_eq(x, 47)
        case SCon{_, _} SNil{}:
            False{}
        case SCon{rh, rt} SCon{ph, pt}:
            Bool.and(Char.is_eq(rh, ph), is_contained_go(rt, pt))

def is_contained_root(root: String, +resolved: String) -> Bool:
    match root:
        case SNil{}:
            False{}
        case SCon{rh, rt}:
            Bool.and(
                Bool.not(has_nul(resolved)),
                is_contained_go(SCon{rh, rt}, resolved))

# Strict eval-binary allowlist: empty list denies all, exact match only, no NUL byte.
def in_allowlist(allow: List<&2, String>, +cand: String) -> Bool:
    match allow:
        case Nil{}:
            False{}
        case Con{h, t}:
            Bool.or(String.eq(h, cand), in_allowlist(t, cand))

def is_allowed_bin(allow: List<&2, String>, +cand: String) -> Bool:
    match cand:
        case SNil{}:
            False{}
        case SCon{+h, +t}:
            Bool.and(
                Bool.not(has_nul(SCon{h, t})),
                in_allowlist(allow, SCon{h, t}))

# Role classification & authorization.
def token_match(+expected: String, +given: String) -> Bool:
    match expected:
        case SNil{}:
            False{}
        case SCon{+eh, +et}:
            String.eq(SCon{eh, et}, given)

def classify_role(read_tok: String, admin_tok: String, +given: String) -> Role:
    Bool.pick(Role, token_match(admin_tok, given), RoleAdmin{},
        Bool.pick(Role, token_match(read_tok, given), RoleRead{}, RoleNone{}))

def authorize(role: Role, action: Action) -> Bool:
    match role action:
        case RoleNone{} _:
            False{}
        case RoleRead{} ActRead{}:
            True{}
        case RoleRead{} ActAdmin{}:
            False{}
        case RoleAdmin{} _:
            True{}

def local_admin(peer: Bool, enabled: Bool, proxy: Bool, required: Bool) -> Bool:
    match peer enabled proxy required:
        case True{} True{} False{} False{}:
            True{}
        case _ _ _ _:
            False{}
