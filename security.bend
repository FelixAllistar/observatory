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
# Rejects NUL byte (0), backslash (92), and empty, "." and ".." segments.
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
            Bool.pick(SegState, U32.is_eq(x, 47), StFail{},
                Bool.pick(SegState, U32.is_eq(x, 46), StDot1{}, StBody{}))
        case StDot1{}:
            Bool.pick(SegState, U32.is_eq(x, 47), StFail{},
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
            False{}
        case StDot1{}:
            False{}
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

def is_safe_rel_path(s: String) -> Bool:
    check_segments(s, StStart{})

# Strict containment: resolved path equals root, or starts with root followed by '/'.
def is_contained_go(root: String, resolved: String) -> Bool:
    match root resolved:
        case SNil{} SNil{}:
            True{}
        case SNil{} SCon{Chr{x}, _}:
            U32.is_eq(x, 47)
        case SCon{_, _} SNil{}:
            False{}
        case SCon{Chr{+x}, SNil{}} SCon{ph, pt}:
            Bool.and(Char.is_eq(Chr{x}, ph), Bool.or(U32.is_eq(x, 47), is_contained_go(SNil{}, pt)))
        case SCon{rh, rt} SCon{ph, pt}:
            Bool.and(Char.is_eq(rh, ph), is_contained_go(rt, pt))

def is_contained_root(root: String, +resolved: String) -> Bool:
    match root:
        case SNil{}:
            False{}
        case SCon{+rh, +rt}:
            Bool.and(Bool.not(has_nul(SCon{rh, rt})),
                Bool.and(Bool.not(has_nul(resolved)), is_contained_go(SCon{rh, rt}, resolved)))

# Strict eval-binary allowlist: empty list denies all, exact match only, no NUL byte.
def in_allowlist(allow: List<&2, String>, +cand: String) -> Bool:
    match allow:
        case Nil{}:
            False{}
        case Con{h, t}:
            Bool.or(String.eq(String.trim(h), cand), in_allowlist(t, cand))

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

def present(s: String) -> Bool:
    match s:
        case SNil{}:
            False{}
        case SCon{_, _}:
            True{}

def credentials_valid(+read: String, +admin: String) -> Bool:
    Bool.and(Bool.not(String.eq(read, admin)), Bool.and(present(read), present(admin)))

def classify_role(+read_tok: String, +admin_tok: String, +given: String) -> Role:
    Bool.pick(Role, present(given),
        Bool.pick(Role, credentials_valid(read_tok, admin_tok),
            Bool.pick(Role, token_match(admin_tok, given), RoleAdmin{},
                Bool.pick(Role, token_match(read_tok, given), RoleRead{}, RoleNone{})),
            RoleNone{}), RoleNone{})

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

type Peer is Data:
    Unknown{}
    Loopback{}
    Remote{}

def local_override(peer: Peer, enabled: Bool, proxy: Bool, required: Bool) -> Bool:
    match peer:
        case Loopback{}:
            local_admin(True{}, enabled, proxy, required)
        case _:
            False{}

def session(role: Role, now: Nat, expires: Nat) -> Role:
    Bool.pick(Role, Nat.is_lt(now, expires), role, RoleNone{})

# The principal has already passed authentication and session checks.
def mutation(role: Role, context_ok: Bool) -> Bool:
    Bool.and(authorize(role, ActAdmin{}), context_ok)

# The identity is the resolved executable object, supplied by the trusted
# launcher. Preserve the argument vector across the approval boundary.
type Executable is Data:
    Binary{path: String, identity: Nat}

type Command is Data:
    Denied{}
    Execute{binary: Executable, argv: List<&2, String>}

def command(allow: List<&2, String>, approved: Nat, bin: Executable, args: List<&2, String>) -> Command:
    match bin:
        case Binary{+path, +id}:
            Bool.pick(Command, Bool.and(Nat.is_eq(id, approved), is_allowed_bin(allow, path)),
                Execute{Binary{path, id}, args}, Denied{})
