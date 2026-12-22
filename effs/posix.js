const fs = require("node:fs");
const {dlopen, ptr} = require("bun:ffi");
const libc = dlopen("libc.so.6", {
    getpeername: {args: ["i32", "ptr", "ptr"], returns: "i32"}
}).symbols;
process.umask(0o077);

io_eff(CID(real), (path, file) => {
    try {
        if (file && !fs.statSync(path).isFile()) {
            return "";
        }
        return fs.realpathSync(path);
    } catch {
        return "";
    }
});

io_eff(CID(trim_file), (path, size) => {
    try {
        fs.truncateSync(path, size);
        return io_done({$: CID(Unit)});
    } catch (e) {
        return io_fail(-e.errno);
    }
});

io_eff(CID(unix), path => {
    const sys = io_sys();
    const bytes = Buffer.from(path);
    if (!bytes.length || bytes.length >= 108 || bytes.includes(0)) {
        return io_fail(22);
    }
    const addr = Buffer.alloc(110);
    addr[0] = 1;
    bytes.copy(addr, 2);
    const fd = sys.socket(1, 5 | 0x800 | 0x80000, 0);
    if (fd < 0) {
        return io_fail(sys.errno());
    }
    const st = fs.lstatSync(path, {throwIfNoEntry: false});
    if (st?.isSocket() && st.uid === process.geteuid() &&
            sys.connect(fd, ptr(addr), 110) < 0 && sys.errno() === 111) {
        fs.unlinkSync(path);
    }
    const size = new Int32Array([4194304]);
    if (sys.setsockopt(fd, 1, 8, ptr(size), 4) < 0 ||
            sys.bind(fd, ptr(addr), 110) < 0 || sys.listen(fd, 128) < 0) {
        const code = sys.errno();
        sys.close(fd);
        return io_fail(code);
    }
    return io_done(fd);
});

io_eff(CID(peer), fd => {
    const addr = Buffer.alloc(16);
    const len = new Uint32Array([16]);
    const ok = libc.getpeername(fd, ptr(addr), ptr(len)) === 0;
    return io_tup(fd, Number(ok && addr[0] === 2 && addr[4] === 127));
});
