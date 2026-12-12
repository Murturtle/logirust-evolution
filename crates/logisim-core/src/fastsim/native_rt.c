/* The native simulation engine (see native.rs): this file, native_nets.c, native_ops.c and
 * native_loop.c are compiled together. The circuit comes in as tables (Ctx). Every function
 * mirrors the Rust code named in its comment exactly (fastsim.rs, data/value.rs and the std
 * components); keep them in sync. Compiled with -fwrapv (Java wraps). */
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#define AI static inline __attribute__((always_inline))
#define NI static __attribute__((noinline))

typedef struct { int32_t w; int64_t e, u, v; } V;
typedef struct { uint32_t slot; int32_t delay; V v; } Out;
/* per-net constants, one 64-byte line per net (native.rs NetInfo) */
typedef struct {
    int32_t w;
    uint32_t dl0, dl1, nt0, nt1, rd0, rd1;
    uint8_t dep, pad[3];
    V pull;
} NetInfo;
typedef struct {
    V *val, *local, *drv, *thr_val;
    uint8_t *thr_ok;
    uint64_t *bits;
    V *st;
    void *rs;
    uint32_t (*cb)(void *, uint32_t, const Out **);
    void *eng;
    /* the circuit (FastSim::Wires and the op parameters, see native.rs) */
    const NetInfo *ni;
    const uint32_t *slot_net, *dl, *nt, *rd, *ts_off, *ts_net;
    const uint32_t *opk, *opp, *par;
    const int32_t *ts_pos;
    const uint8_t *tpull;
    uint64_t lo, nwords, evals;
    uint32_t limit;
    int32_t tick, osc, gue;
} Ctx;
#define SLOT_NET (c->slot_net)
#define DL (c->dl)
#define NT (c->nt)
#define RD (c->rd)
#define TS_OFF (c->ts_off)
#define TS_NET (c->ts_net)
#define TS_POS (c->ts_pos)
#define TPULL (c->tpull)
#define NI_(n) (c->ni[n])

#define NOS 0xffffffffu
static const V NILV = {0, 0, 0, 0};
static const V FV = {1, 0, 0, 0};
static const V TV = {1, 0, 0, 1};
static const V UV = {1, 0, 1, 0};
static const V EV = {1, 1, 0, 0};

AI V mk(int32_t w, int64_t e, int64_t u, int64_t v) {
    V r;
    r.w = w; r.e = e; r.u = u; r.v = v;
    return r;
}
/* Field by field: a whole-struct copy makes gcc go through the stack with mixed-size stores
 * and a vector load, which stalls store forwarding. */
#define VST(dst, src) do { V t_ = (src); V *d_ = &(dst); d_->w = t_.w; d_->e = t_.e; d_->u = t_.u; d_->v = t_.v; } while (0)
AI int veq(V a, V b) { return a.w == b.w && a.e == b.e && a.u == b.u && a.v == b.v; }
/* Java `long << n` (count masked to 6 bits) */
AI int64_t shl(int64_t v, int32_t n) { return (int64_t)((uint64_t)v << (n & 63)); }
AI int64_t wmask(int32_t w) { return w == 64 ? -1 : ~shl(-1, w); }
/* QUIRK (kept, see value.rs int_width_mask): an int shift */
AI int64_t iwmask(int32_t w) {
    return w == 64 ? -1 : (int64_t)(int32_t)~((uint32_t)0xffffffffu << (w & 31));
}

/* Value::create */
AI V vcreate(int32_t w, int64_t e, int64_t u, int64_t v) {
    if (w == 0) return NILV;
    if (w == 1) {
        if (e & 1) return EV;
        if (u & 1) return UV;
        if (v & 1) return TV;
        return FV;
    }
    int64_t m = wmask(w);
    e &= m;
    u = u & m & ~e;
    v = v & m & ~u & ~e;
    return mk(w, e, u, v);
}
AI V vunknown(int32_t w) { return vcreate(w, 0, -1, 0); }
AI V verror(int32_t w) { return vcreate(w, -1, 0, 0); }
AI V vknown(int32_t w, int64_t x) { return vcreate(w, 0, 0, x); }
AI int vfully(V a) { return a.w > 0 && a.e == 0 && a.u == 0; }
AI int64_t vlong(V a) { return (a.e != 0 || a.u != 0) ? -1 : a.v; }

/* Value::get */
AI V vget(V a, int32_t i) {
    if (i < 0 || i >= a.w) return EV;
    int64_t m = shl(1, i);
    if (a.e & m) return EV;
    if (a.u & m) return UV;
    if (a.v & m) return TV;
    return FV;
}
/* Value::set (the panicking cases leave the value as it is) */
AI V vset(V a, int32_t i, V b) {
    if (b.w != 1 || i < 0 || i >= a.w) return a;
    if (a.w == 1) return b;
    int64_t m = ~shl(1, i);
    return vcreate(a.w, (a.e & m) | shl(b.e, i), (a.u & m) | shl(b.u, i), (a.v & m) | shl(b.v, i));
}
AI V vand(V a, V b) {
    if (a.w == 1 && b.w == 1) {
        if (veq(a, FV) || veq(b, FV)) return FV;
        if (veq(a, TV) && veq(b, TV)) return TV;
        return EV;
    }
    int64_t f0 = ~a.v & ~a.e & ~a.u, f1 = ~b.v & ~b.e & ~b.u, fs = f0 | f1;
    return vcreate(a.w > b.w ? a.w : b.w, (a.e | b.e | a.u | b.u) & ~fs, 0, a.v & b.v);
}
AI V vor(V a, V b) {
    if (a.w == 1 && b.w == 1) {
        if (veq(a, TV) || veq(b, TV)) return TV;
        if (veq(a, FV) && veq(b, FV)) return FV;
        return EV;
    }
    int64_t t0 = a.v & ~a.e & ~a.u, t1 = b.v & ~b.e & ~b.u, ts = t0 | t1;
    return vcreate(a.w > b.w ? a.w : b.w, (a.e | b.e | a.u | b.u) & ~ts, 0, a.v | b.v);
}
AI V vxor(V a, V b) {
    if (a.w <= 1 && b.w <= 1) {
        if (veq(a, EV) || veq(b, EV)) return EV;
        if (veq(a, UV) || veq(b, UV)) return EV;
        if (veq(a, NILV) || veq(b, NILV)) return EV;
        return (veq(a, TV) == veq(b, TV)) ? FV : TV;
    }
    return vcreate(a.w > b.w ? a.w : b.w, a.e | b.e | a.u | b.u, 0, a.v ^ b.v);
}
AI V vnot(V a) {
    if (a.w <= 1) {
        if (veq(a, TV)) return FV;
        if (veq(a, FV)) return TV;
        return EV;
    }
    return vcreate(a.w, a.e | a.u, 0, ~a.v);
}
/* Value::combine */
AI V vcombine(V a, V b) {
    if (veq(a, NILV)) return b;
    if (veq(b, NILV)) return a;
    if (a.w == 1 && b.w == 1) {
        if (veq(a, b)) return a;
        if (veq(a, UV)) return b;
        if (veq(b, UV)) return a;
        return EV;
    }
    if (a.w == b.w) {
        int64_t dis = (a.v ^ b.v) & ~(a.u | b.u);
        return vcreate(a.w, a.e | b.e | dis, a.u & b.u, a.v | b.v);
    }
    int64_t tk = ~a.u & iwmask(a.w), ok = ~b.u & iwmask(b.w);
    int64_t dis = (a.v ^ b.v) & tk & ok;
    return vcreate(a.w > b.w ? a.w : b.w, a.e | b.e | dis, ~tk & ~ok, a.v | b.v);
}
/* Value::extend_width */
AI V vextend(V a, int32_t nw, V o) {
    if (a.w == nw) return a;
    int64_t inv = a.w == 64 ? 0 : shl(-1, a.w);
    if (veq(o, EV)) return vcreate(nw, a.e | inv, a.u, a.v);
    if (veq(o, FV)) return vcreate(nw, a.e, a.u, a.v);
    if (veq(o, TV)) return vcreate(nw, a.e, a.u, a.v | inv);
    return vcreate(nw, a.e, a.u | inv, a.v);
}
/* Value::pull_each_bit_towards (the panicking case leaves the value as it is) */
AI V vpull(V a, V b) {
    if (a.w <= 0 || a.u == 0 || b.w <= 0) return a;
    if (veq(b, EV)) return vcreate(a.w, a.e | a.u, 0, a.v);
    if (veq(b, TV)) return vcreate(a.w, a.e, 0, a.v | a.u);
    if (veq(b, FV)) return vcreate(a.w, a.e, 0, a.v);
    return a;
}
/* Value.equal(drivenValue, v): a driver slot of width -1 is null */
AI int drv_eq(V d, V v) {
    int dn = d.w < 0 || veq(d, NILV);
    if (dn && veq(v, NILV)) return 1;
    return d.w >= 0 && veq(d, v);
}
/* Value::from_bits over per-bit planes of `n` bits */
AI V from_planes(int32_t n, int64_t e, int64_t u, int64_t v) {
    if (n <= 0) return NILV;
    return vcreate(n, e, u, v);
}
/* gates::pull_output; mode 1 = 0Z, 2 = Z1 */
static V pull_output(V r, int mode) {
    if (mode == 0) return r;
    if (r.w <= 0) return NILV;
    int64_t m = wmask(r.w);
    int64_t E = r.e & m, U = r.u & ~E & m, T = r.v & ~E & ~U & m, F = ~E & ~U & ~r.v & m;
    if (mode == 1) { U |= T; T = 0; }
    else U |= F;
    return from_planes(r.w, E, U, T);
}
/* gates::repair */
static V repair(V v, int32_t ww, int mode, int gue) {
    V r = v;
    if (gue) {
        int32_t vw = v.w;
        if (vw == ww && vfully(v)) return v;
        int64_t e = 0, t = 0;
        for (int32_t i = 0; i < ww; i++) {
            V b = i < vw ? vget(v, i) : EV;
            if (!vfully(b)) b = EV;
            if (veq(b, EV)) e |= shl(1, i);
            else if (veq(b, TV)) t |= shl(1, i);
        }
        r = ww == 1 ? (e ? EV : (t ? TV : FV)) : from_planes(ww, e, 0, t);
    }
    return pull_output(r, mode);
}
/* gates::compute_exactly_one */
static V exactly_one(const V *in, int n) {
    int32_t w = in[0].w;
    int64_t e = 0, t = 0;
    for (int32_t i = 0; i < w; i++) {
        int count = 0;
        for (int k = 0; k < n; k++) {
            V b = vget(in[k], i);
            if (veq(b, TV)) count++;
            else if (veq(b, FV)) {}
            else { count = -1; break; }
        }
        if (count < 0) e |= shl(1, i);
        else if (count == 1) t |= shl(1, i);
    }
    return from_planes(w, e, 0, t);
}
/* memory::update_clock; trig 0 rising, 1 falling, 2 high, 3 low */
AI int update_clock(V *last, V ck, int trig) {
    V old = *last;
    *last = ck;
    switch (trig) {
    case 0: return veq(old, FV) && veq(ck, TV);
    case 1: return veq(old, TV) && veq(ck, FV);
    case 2: return veq(ck, TV);
    default: return veq(ck, FV);
    }
}

/* ---- event wheel (fastsim.rs Wheel) ---- */
#define WHEEL 256u
typedef struct { uint32_t slot; V v; } Ev;
typedef struct { uint64_t at; uint32_t slot; V v; } Far;
typedef struct { Ev *p; uint32_t n, cap; } Bucket;
typedef struct { uint32_t net; V old; } Touch;
typedef struct {
    uint64_t now, count;
    uint32_t *queued, *stamp, stamp_now, nslots, nnets, nfar, capfar, nlist, caplist;
    Touch *touched;
    Far *far;
    Ev *list;
    Bucket b[WHEEL];
} Eng;

NI void *grow(void *p, uint32_t *cap, size_t elem) {
    uint32_t c = *cap ? *cap * 2 : 16;
    void *q = realloc(p, (size_t)c * elem);
    if (!q) abort();
    *cap = c;
    return q;
}
AI void wpush(Eng *g, uint64_t at, uint32_t slot, V v) {
    if (at - g->now < WHEEL) {
        Bucket *b = &g->b[at & (WHEEL - 1)];
        if (b->n == b->cap) b->p = (Ev *)grow(b->p, &b->cap, sizeof(Ev));
        b->p[b->n].slot = slot;
        VST(b->p[b->n].v, v);
        b->n++;
        g->count++;
    } else {
        if (g->nfar == g->capfar) g->far = (Far *)grow(g->far, &g->capfar, sizeof(Far));
        g->far[g->nfar].at = at;
        g->far[g->nfar].slot = slot;
        VST(g->far[g->nfar].v, v);
        g->nfar++;
    }
}
AI int wnext(Eng *g, uint64_t *out) {
    int found = 0;
    uint64_t best = 0;
    if (g->count > 0) {
        for (uint64_t t = g->now + 1; t < g->now + WHEEL; t++) {
            if (g->b[t & (WHEEL - 1)].n) { best = t; found = 1; break; }
        }
    }
    for (uint32_t k = 0; k < g->nfar; k++) {
        if (!found || g->far[k].at < best) { best = g->far[k].at; found = 1; }
    }
    *out = best;
    return found;
}
NI void wtake(Eng *g, uint64_t t) {
    g->nlist = 0;
    if (g->nfar) {
        uint32_t keep = 0;
        for (uint32_t k = 0; k < g->nfar; k++) {
            if (g->far[k].at == t) {
                if (g->nlist == g->caplist) g->list = (Ev *)grow(g->list, &g->caplist, sizeof(Ev));
                g->list[g->nlist].slot = g->far[k].slot;
                g->list[g->nlist].v = g->far[k].v;
                g->nlist++;
            } else {
                g->far[keep++] = g->far[k];
            }
        }
        g->nfar = keep;
    }
    Bucket *b = &g->b[t & (WHEEL - 1)];
    if (g->nlist == 0) {
        /* hand the bucket's buffer over instead of copying it */
        Ev *p = g->list;
        uint32_t cap = g->caplist;
        g->list = b->p;
        g->caplist = b->cap;
        g->nlist = b->n;
        g->count -= b->n;
        b->p = p;
        b->cap = cap;
        b->n = 0;
        return;
    }
    while (g->nlist + b->n > g->caplist) g->list = (Ev *)grow(g->list, &g->caplist, sizeof(Ev));
    if (b->n) memcpy(g->list + g->nlist, b->p, (size_t)b->n * sizeof(Ev));
    g->nlist += b->n;
    g->count -= b->n;
    b->n = 0;
}
static void wclear(Eng *g) {
    for (uint32_t k = 0; k < WHEEL; k++) g->b[k].n = 0;
    g->count = 0;
    g->nfar = 0;
    memset(g->queued, 0, (size_t)g->nslots * 4);
}

void *lr_new(uint32_t nslots, uint32_t nnets) {
    Eng *g = (Eng *)calloc(1, sizeof(Eng));
    if (!g) return 0;
    g->nslots = nslots;
    g->nnets = nnets;
    g->queued = (uint32_t *)calloc((size_t)nslots + 1, 4);
    g->stamp = (uint32_t *)calloc((size_t)nnets + 1, 4);
    g->touched = (Touch *)calloc((size_t)nnets + 1, sizeof(Touch));
    if (!g->queued || !g->stamp || !g->touched) {
        free(g->queued); free(g->stamp); free(g->touched); free(g);
        return 0;
    }
    return g;
}
void lr_free(void *p) {
    Eng *g = (Eng *)p;
    if (!g) return;
    for (uint32_t k = 0; k < WHEEL; k++) free(g->b[k].p);
    free(g->queued); free(g->stamp); free(g->touched); free(g->far); free(g->list);
    free(g);
}
uint32_t lr_abi(void) {
    return (uint32_t)(sizeof(NetInfo) * 1000000 + sizeof(Ctx) * 1000 + sizeof(V) * 10 + sizeof(Out) / 8);
}

/* ---- scheduler (fastsim.rs Sched; every op is in the bitmap) ---- */
AI void mark(Ctx *c, uint32_t op) {
    uint64_t w = op >> 6;
    c->bits[w] |= (uint64_t)1 << (op & 63);
    if (w < c->lo) c->lo = w;
}
AI int64_t pop(Ctx *c) {
    while (c->lo < c->nwords) {
        uint64_t w = c->bits[c->lo];
        if (w) {
            c->bits[c->lo] = w & (w - 1);
            return (int64_t)((c->lo << 6) | (uint64_t)__builtin_ctzll(w));
        }
        c->lo++;
    }
    return -1;
}

NI void emit_push(Eng *g, uint32_t slot, V v, int32_t delay) {
    g->queued[slot]++;
    wpush(g, g->now + (uint64_t)(delay < 1 ? 1 : delay), slot, v);
}
/* the no-change test inline (most outputs do not change), the scheduling out of line */
AI void emit(Ctx *c, Eng *g, uint32_t slot, V v, int32_t delay) {
    if (g->queued[slot] == 0 && drv_eq(c->drv[slot], v)) return;
    emit_push(g, slot, v, delay);
}
