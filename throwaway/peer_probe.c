/* Throwaway (handoff 018g-2, item 5): what each call on a Unix stream socket answers once the
 * peer has closed. Not part of the product. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <sys/un.h>
#include <sys/utsname.h>
#include <unistd.h>
#ifdef __APPLE__
#include <sys/ucred.h>
#endif

static const char *PATH = "s.sock";

static const char *ename(int e) {
    switch (e) {
    case 0: return "ok";
    case EINVAL: return "EINVAL";
    case ENOTCONN: return "ENOTCONN";
    case ECONNRESET: return "ECONNRESET";
    case ECONNREFUSED: return "ECONNREFUSED";
    case EPIPE: return "EPIPE";
    case EAGAIN: return "EAGAIN";
    case ECONNABORTED: return "ECONNABORTED";
    case ENOENT: return "ENOENT";
    case EBADF: return "EBADF";
    case EADDRNOTAVAIL: return "EADDRNOTAVAIL";
    default: {
        static char b[32];
        snprintf(b, sizeof b, "errno%d", e);
        return b;
    }
    }
}

enum { C_EPID, C_PEEREID, C_PEERPID, C_PEERCRED, C_SOERROR, C_RCVTIMEO, C_NONBLOCK, C_READ, C_WRITE, C_TOKIO, NCALLS };
#ifdef __APPLE__
static const char *CALL[NCALLS] = {"LOCAL_PEEREPID", "getpeereid", "LOCAL_PEERPID", "LOCAL_PEERCRED",
                                   "SO_ERROR", "SO_RCVTIMEO", "F_SETFL", "read", "write",
                                   "tokio-order(EPID,getpeereid)"};
#else
static const char *CALL[NCALLS] = {"-", "getpeereid(SO_PEERCRED)", "-", "SO_PEERCRED",
                                   "SO_ERROR", "SO_RCVTIMEO", "F_SETFL", "read", "write",
                                   "tokio-order(SO_PEERCRED)"};
#endif

/* The result of one call on fd: a text. */
static void call(int fd, int which, char *out, size_t n) {
    errno = 0;
    switch (which) {
    case C_EPID: {
#ifdef __APPLE__
        pid_t p = -1;
        socklen_t l = sizeof p;
        if (getsockopt(fd, SOL_LOCAL, LOCAL_PEEREPID, &p, &l) != 0) snprintf(out, n, "%s", ename(errno));
        else snprintf(out, n, "ok(len %u)", (unsigned)l);
#else
        snprintf(out, n, "-");
#endif
        return;
    }
    case C_PEEREID: {
#ifdef __APPLE__
        uid_t u;
        gid_t g;
        if (getpeereid(fd, &u, &g) != 0) snprintf(out, n, "%s", ename(errno));
        else snprintf(out, n, "ok(uid %s)", u == geteuid() ? "own" : "other");
#else
        struct ucred c;
        socklen_t l = sizeof c;
        if (getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &c, &l) != 0) snprintf(out, n, "%s", ename(errno));
        else snprintf(out, n, "ok(uid %s, pid %s)", c.uid == geteuid() ? "own" : "other", c.pid > 0 ? "given" : "none");
#endif
        return;
    }
    case C_PEERPID: {
#ifdef __APPLE__
        pid_t p = -1;
        socklen_t l = sizeof p;
        if (getsockopt(fd, SOL_LOCAL, LOCAL_PEERPID, &p, &l) != 0) snprintf(out, n, "%s", ename(errno));
        else snprintf(out, n, "ok(len %u)", (unsigned)l);
#else
        snprintf(out, n, "-");
#endif
        return;
    }
    case C_PEERCRED: {
#ifdef __APPLE__
        struct xucred c;
        socklen_t l = sizeof c;
        if (getsockopt(fd, SOL_LOCAL, LOCAL_PEERCRED, &c, &l) != 0) snprintf(out, n, "%s", ename(errno));
        else snprintf(out, n, "ok(len %u)", (unsigned)l);
#else
        call(fd, C_PEEREID, out, n);
#endif
        return;
    }
    case C_SOERROR: {
        int v = 0;
        socklen_t l = sizeof v;
        if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &v, &l) != 0) snprintf(out, n, "fails %s", ename(errno));
        else snprintf(out, n, "value %s", v ? ename(v) : "0");
        return;
    }
    case C_RCVTIMEO: {
        struct timeval t = {1, 0};
        if (setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t) != 0) snprintf(out, n, "%s", ename(errno));
        else snprintf(out, n, "ok");
        return;
    }
    case C_NONBLOCK: {
        int f = fcntl(fd, F_GETFL);
        if (f < 0 || fcntl(fd, F_SETFL, f | O_NONBLOCK) != 0) snprintf(out, n, "%s", ename(errno));
        else snprintf(out, n, "ok");
        return;
    }
    case C_READ: {
        char b[16];
        fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK);
        errno = 0;
        ssize_t r = read(fd, b, sizeof b);
        if (r < 0) snprintf(out, n, "%s", ename(errno));
        else if (r == 0) snprintf(out, n, "end of stream");
        else snprintf(out, n, "%zd bytes", r);
        return;
    }
    case C_WRITE: {
        ssize_t r = write(fd, "x", 1);
        if (r < 0) snprintf(out, n, "%s", ename(errno));
        else snprintf(out, n, "ok");
        return;
    }
    case C_TOKIO: {
#ifdef __APPLE__
        call(fd, C_EPID, out, n);
        if (strncmp(out, "ok", 2) != 0) return;
        call(fd, C_PEEREID, out, n);
#else
        call(fd, C_PEEREID, out, n);
#endif
        return;
    }
    }
}

static struct sockaddr_un addr(void) {
    struct sockaddr_un a;
    memset(&a, 0, sizeof a);
    a.sun_family = AF_UNIX;
    strncpy(a.sun_path, PATH, sizeof a.sun_path - 1);
    return a;
}

static int listener(void) {
    struct sockaddr_un a = addr();
    unlink(PATH);
    int l = socket(AF_UNIX, SOCK_STREAM, 0);
    if (bind(l, (struct sockaddr *)&a, sizeof a) != 0 || listen(l, 128) != 0) {
        perror("listener");
        exit(1);
    }
    return l;
}

static int client(void) {
    struct sockaddr_un a = addr();
    int c = socket(AF_UNIX, SOCK_STREAM, 0);
    if (connect(c, (struct sockaddr *)&a, sizeof a) != 0) {
        int e = errno;
        close(c);
        errno = e;
        return -1;
    }
    return c;
}

enum {
    S_C_OPEN, S_C_ACCEPTED_CLOSED, S_C_NEVER_LISTENER_CLOSED, S_C_NEVER_LISTENER_OPEN,
    S_C_ACCEPTED_WROTE_CLOSED, S_C_ACCEPTED_CLOSED_THEN_LISTENER, S_C_ACCEPTED_OPEN_LISTENER_CLOSED,
    S_D_OPEN, S_D_CLOSED_BEFORE_ACCEPT, S_D_CLOSED_AFTER_ACCEPT, S_D_WROTE_CLOSED_BEFORE_ACCEPT, NSCEN
};
static const char *SCEN[NSCEN] = {
    "client reads: peer accepted, open (control)",
    "client reads: peer accepted, then closed",
    "client reads: never accepted, listener closed",
    "client reads: never accepted, listener open (pending)",
    "client reads: peer accepted, wrote, closed",
    "client reads: accepted, closed, then listener closed",
    "client reads: accepted and open, listener closed",
    "daemon reads: client open at accept (control)",
    "daemon reads: client closed BEFORE accept",
    "daemon reads: client closed AFTER accept",
    "daemon reads: client wrote, closed before accept",
};

static void one(int scen, int which) {
    int l = listener(), reader = -1, other = -1, c;
    char out[96];
    c = client();
    if (c < 0) {
        printf("  %-52s %-30s connect fails %s\n", SCEN[scen], CALL[which], ename(errno));
        close(l);
        return;
    }
    switch (scen) {
    case S_C_OPEN: other = accept(l, 0, 0); reader = c; break;
    case S_C_ACCEPTED_CLOSED: close(accept(l, 0, 0)); reader = c; break;
    case S_C_NEVER_LISTENER_CLOSED: close(l); l = -1; reader = c; break;
    case S_C_NEVER_LISTENER_OPEN: reader = c; break;
    case S_C_ACCEPTED_WROTE_CLOSED: {
        int s = accept(l, 0, 0);
        if (write(s, "hello", 5) != 5) perror("write");
        close(s);
        reader = c;
        break;
    }
    case S_C_ACCEPTED_CLOSED_THEN_LISTENER: close(accept(l, 0, 0)); close(l); l = -1; reader = c; break;
    case S_C_ACCEPTED_OPEN_LISTENER_CLOSED: other = accept(l, 0, 0); close(l); l = -1; reader = c; break;
    case S_D_OPEN: reader = accept(l, 0, 0); other = c; break;
    case S_D_CLOSED_BEFORE_ACCEPT: close(c); reader = accept(l, 0, 0); break;
    case S_D_CLOSED_AFTER_ACCEPT: reader = accept(l, 0, 0); close(c); break;
    case S_D_WROTE_CLOSED_BEFORE_ACCEPT:
        if (write(c, "hello", 5) != 5) perror("write");
        close(c);
        reader = accept(l, 0, 0);
        break;
    }
    if (reader < 0) {
        printf("  %-52s %-30s accept fails %s\n", SCEN[scen], CALL[which], ename(errno));
    } else {
        call(reader, which, out, sizeof out);
        printf("  %-52s %-30s %s\n", SCEN[scen], CALL[which], out);
        close(reader);
    }
    if (other >= 0) close(other);
    if (l >= 0) close(l);
}

/* ---- the race: the peer closes while the reader calls ---- */

struct tally { char word[96]; long count; };
static void add(struct tally *t, int *n, const char *w) {
    for (int i = 0; i < *n; i++)
        if (strcmp(t[i].word, w) == 0) { t[i].count++; return; }
    if (*n < 32) { snprintf(t[*n].word, sizeof t[*n].word, "%s", w); t[*n].count = 1; (*n)++; }
}

static void spin(unsigned *seed, int max) {
    int k = rand_r(seed) % max;
    for (volatile int i = 0; i < k; i++) {}
}

static volatile int race_listener;
static void *accept_and_close(void *arg) {
    unsigned seed = 7;
    (void)arg;
    for (;;) {
        int s = accept(race_listener, 0, 0);
        if (s < 0) return 0;
        spin(&seed, 4000);
        close(s);
    }
}

static void race_client_reads(int which, long rounds) {
    struct tally t[32];
    int n = 0;
    unsigned seed = 11;
    race_listener = listener();
    pthread_t th;
    pthread_create(&th, 0, accept_and_close, 0);
    for (long i = 0; i < rounds; i++) {
        char out[96];
        int c = client();
        if (c < 0) { add(t, &n, "connect fails"); continue; }
        spin(&seed, 4000);
        call(c, which, out, sizeof out);
        add(t, &n, out);
        close(c);
    }
    shutdown(race_listener, SHUT_RDWR);
    close(race_listener);
    /* a blocked accept does not always return when the listener closes: do not join */
    pthread_detach(th);
    printf("  race, client reads %-30s", CALL[which]);
    for (int i = 0; i < n; i++) printf("  %s=%ld", t[i].word, t[i].count);
    printf("\n");
}

static void *connect_and_close(void *arg) {
    unsigned seed = 5;
    long rounds = (long)arg;
    for (long i = 0; i < rounds; i++) {
        int c = client();
        if (c < 0) { i--; usleep(50); continue; }
        spin(&seed, 4000);
        close(c);
    }
    return 0;
}

static void race_daemon_reads(int which, long rounds) {
    struct tally t[32];
    int n = 0;
    unsigned seed = 13;
    int l = listener();
    pthread_t th;
    pthread_create(&th, 0, connect_and_close, (void *)rounds);
    for (long i = 0; i < rounds; i++) {
        char out[96];
        int s = accept(l, 0, 0);
        if (s < 0) { snprintf(out, sizeof out, "accept fails %s", ename(errno)); add(t, &n, out); continue; }
        spin(&seed, 4000);
        call(s, which, out, sizeof out);
        add(t, &n, out);
        close(s);
    }
    pthread_join(th, 0);
    close(l);
    printf("  race, daemon reads %-30s", CALL[which]);
    for (int i = 0; i < n; i++) printf("  %s=%ld", t[i].word, t[i].count);
    printf("\n");
}

/* never accepted: the listener closes while the client reads */
static void *close_listener(void *arg) {
    unsigned seed = (unsigned)(long)arg;
    spin(&seed, 20000);
    close(race_listener);
    return 0;
}

static void race_never_accepted(int which, long rounds) {
    struct tally t[32];
    int n = 0;
    unsigned seed = 17;
    for (long i = 0; i < rounds; i++) {
        char out[96];
        race_listener = listener();
        int c = client();
        if (c < 0) { add(t, &n, "connect fails"); close(race_listener); continue; }
        pthread_t th;
        pthread_create(&th, 0, close_listener, (void *)(long)(i + 1));
        spin(&seed, 20000);
        call(c, which, out, sizeof out);
        add(t, &n, out);
        pthread_join(th, 0);
        close(c);
    }
    printf("  race, never accepted %-30s", CALL[which]);
    for (int i = 0; i < n; i++) printf("  %s=%ld", t[i].word, t[i].count);
    printf("\n");
}

int main(int argc, char **argv) {
    signal(SIGPIPE, SIG_IGN);
    setvbuf(stdout, 0, _IOLBF, 0);
    long rounds = argc > 1 ? atol(argv[1]) : 20000;
    struct utsname u;
    uname(&u);
    printf("%s %s %s\n", u.sysname, u.release, u.machine);
    printf("== forced order ==\n");
    for (int s = 0; s < NSCEN; s++)
        for (int w = 0; w < NCALLS; w++) one(s, w);
    printf("== races, %ld rounds each ==\n", rounds);
    int calls[] = {C_TOKIO, C_EPID, C_PEEREID, C_SOERROR, C_READ};
    for (unsigned i = 0; i < sizeof calls / sizeof *calls; i++) race_client_reads(calls[i], rounds);
    for (unsigned i = 0; i < sizeof calls / sizeof *calls; i++) race_daemon_reads(calls[i], rounds);
    for (unsigned i = 0; i < sizeof calls / sizeof *calls; i++) race_never_accepted(calls[i], rounds / 4);
    unlink(PATH);
    return 0;
}
