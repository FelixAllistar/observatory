#include <sys/stat.h>
#include <sys/un.h>
#include <limits.h>

static Term unix_listener(Env e, Term* f, IoWork* w) {
    struct sockaddr_un addr = {.sun_family = AF_UNIX};
    u64 len;
    char* path = io_cstr(e, f[0], &len);
    if (!len || len >= sizeof(addr.sun_path) || io_nul(path, len)) {
        free(path);
        return io_fail(e, EINVAL, NULL);
    }
    memcpy(addr.sun_path, path, len + 1);
    free(path);

    int fd = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
    if (fd < 0) {
        return io_fail(e, errno, NULL);
    }
    struct sockaddr* sa = (struct sockaddr*)&addr;
    struct stat st;
    if (lstat(addr.sun_path, &st) == 0 && S_ISSOCK(st.st_mode)
            && st.st_uid == geteuid() && connect(fd, sa, sizeof(addr)) < 0
            && errno == ECONNREFUSED) {
        unlink(addr.sun_path);
    }
    int size = 4 * 1024 * 1024;
    if (setsockopt(fd, SOL_SOCKET, SO_RCVBUF, &size, sizeof(size)) < 0
            || bind(fd, sa, sizeof(addr)) < 0 || listen(fd, 128) < 0) {
        int code = errno;
        close(fd);
        return io_fail(e, code, NULL);
    }
    return io_done(e, io_hand(fd));
}

static Term peer_local(Env e, Term* f, IoWork* w) {
    struct sockaddr_in addr = {0};
    socklen_t len = sizeof(addr);
    int ok = getpeername(io_hand_v(f[0]), (struct sockaddr*)&addr, &len) == 0
        && addr.sin_family == AF_INET && (ntohl(addr.sin_addr.s_addr) >> 24) == 127;
    return io_tup(e, f[0], ok);
}

static Term canonical(Env e, Term* f, IoWork* w) {
    u64 len;
    char* path = io_cstr(e, f[0], &len);
    char buf[PATH_MAX];
    int ok = !io_nul(path, len) && realpath(path, buf) != NULL;
    free(path);
    struct stat st;
    if (ok && f[1]) {
        ok = stat(buf, &st) == 0 && S_ISREG(st.st_mode);
    }
    return io_str(e, buf, ok ? strlen(buf) : 0);
}

static Term trim_file(Env e, Term* f, IoWork* w) {
    u64 len;
    char* path = io_cstr(e, f[0], &len);
    int rc = truncate(path, f[1]);
    free(path);
    return rc == 0 ? io_done(e, term_pak(CID(Unit), 0)) : io_fail(e, errno, NULL);
}

static void __attribute__((constructor)) posix_use(void) {
    umask(0077);
    io_eff(CID(unix), unix_listener);
    io_eff(CID(peer), peer_local);
    io_eff(CID(real), canonical);
    io_eff(CID(trim_file), trim_file);
}
