/* ---- nets (fastsim.rs Wires, drive, update_net, recompute) ---- */
AI void mark_readers(Ctx *c, uint32_t n) {
    for (uint32_t k = NI_(n).rd0, k1 = NI_(n).rd1; k < k1; k++) mark(c, RD[k]);
}
/* Wires::combine */
AI V combine_net(Ctx *c, uint32_t n) {
    int32_t width = NI_(n).w;
    if (width <= 0) return NILV;
    uint32_t d0 = NI_(n).dl0, d1 = NI_(n).dl1;
    int count = 0;
    V only = NILV;
    for (uint32_t k = d0; k < d1; k++) {
        V d = c->drv[DL[k]];
        if (d.w >= 0) { count++; only = d; }
    }
    if (count == 0) return vunknown(width);
    if (count == 1 && only.w == width && !veq(only, NILV)) return only;
    /* Value::combine_like_widths over the non-null drivers */
    for (uint32_t k = d0; k < d1; k++) {
        V d = c->drv[DL[k]];
        if (d.w < 0 || veq(d, NILV)) continue;
        int64_t e = d.e, u = d.u, v = d.v;
        for (uint32_t j = k + 1; j < d1; j++) {
            V x = c->drv[DL[j]];
            if (x.w < 0 || veq(x, NILV)) continue;
            if (x.w != width) continue;
            int64_t dis = (v ^ x.v) & ~(u | x.u);
            e |= x.e | dis;
            u &= x.u;
            v |= x.v;
        }
        return vcreate(width, e, u, v);
    }
    return vunknown(width);
}
/* Wires::thread_value */
AI V thread_value(Ctx *c, uint32_t t) {
    if (c->thr_ok[t]) return c->thr_val[t];
    V tv = UV;
    for (uint32_t k = TS_OFF[t]; k < TS_OFF[t + 1]; k++) {
        V v = c->local[TS_NET[k]];
        if (!veq(v, NILV)) tv = vcombine(tv, vget(v, TS_POS[k]));
    }
    if (veq(tv, UV)) {
        uint8_t p = TPULL[t];
        if (p & 1) tv = TV;
        else if (p & 2) tv = FV;
        else if (p & 4) tv = EV;
    }
    VST(c->thr_val[t], tv);
    c->thr_ok[t] = 1;
    return tv;
}
/* Wires::value_of */
AI V value_of(Ctx *c, uint32_t n) {
    int32_t width = NI_(n).w;
    if (width <= 0) return NILV;
    if (!NI_(n).dep) return vpull(c->local[n], NI_(n).pull);
    uint32_t t0 = NI_(n).nt0;
    if (width == 1) return thread_value(c, NT[t0]);
    int64_t e = 0, u = 0, v = 0;
    for (uint32_t k = t0, k1 = NI_(n).nt1; k < k1; k++) {
        int64_t m = shl(1, (int32_t)(k - t0));
        V tv = thread_value(c, NT[k]);
        if (veq(tv, TV)) v |= m;
        else if (veq(tv, FV)) {}
        else if (veq(tv, UV)) u |= m;
        else e |= m;
    }
    return mk(width, e, u, v);
}
AI void recompute(Ctx *c, uint32_t n) {
    V v = value_of(c, n);
    if (!veq(v, c->val[n])) {
        VST(c->val[n], v);
        mark_readers(c, n);
    }
}
AI void update_net(Ctx *c, Eng *g, uint32_t n) {
    V local = combine_net(c, n);
    V old = c->local[n];
    if (veq(local, old)) return;
    VST(c->local[n], local);
    if (!NI_(n).dep) { recompute(c, n); return; }
    uint32_t t0 = NI_(n).nt0;
    int32_t width = NI_(n).w;
    uint64_t diff = (uint64_t)((old.e ^ local.e) | (old.u ^ local.u) | (old.v ^ local.v));
    if (old.w != width || local.w != width) diff = ~(uint64_t)0;
    if (width < 64) diff &= ((uint64_t)1 << (width & 63)) - 1;
    g->stamp_now++;
    if (g->stamp_now == 0) {
        memset(g->stamp, 0, (size_t)g->nnets * 4);
        g->stamp_now = 1;
    }
    uint32_t now = g->stamp_now, nt = 0;
    Touch *touched = g->touched;
    while (diff) {
        uint32_t i = (uint32_t)__builtin_ctzll(diff);
        diff &= diff - 1;
        uint32_t t = NT[t0 + i];
        uint8_t was_ok = c->thr_ok[t];
        V old_tv = c->thr_val[t];
        c->thr_ok[t] = 0;
        V tv = thread_value(c, t);
        if (was_ok && veq(old_tv, tv)) continue;
        for (uint32_t k = TS_OFF[t]; k < TS_OFF[t + 1]; k++) {
            uint32_t m = TS_NET[k];
            if (g->stamp[m] != now) {
                g->stamp[m] = now;
                touched[nt].net = m;
                VST(touched[nt].old, c->val[m]);
                nt++;
            }
            if (NI_(m).dep) VST(c->val[m], NI_(m).w == 1 ? tv : vset(c->val[m], TS_POS[k], tv));
        }
    }
    for (uint32_t k = 0; k < nt; k++) {
        uint32_t m = touched[k].net;
        if (!NI_(m).dep) recompute(c, m);
        else if (!veq(c->val[m], touched[k].old)) mark_readers(c, m);
    }
}
/* fastsim.rs drive */
AI void drive(Ctx *c, Eng *g, uint32_t slot, V v) {
    uint32_t n = SLOT_NET[slot];
    if (NI_(n).w <= 0) return;
    if (drv_eq(c->drv[slot], v)) return;
    VST(c->drv[slot], v);
    update_net(c, g, n);
}
NI void callback(Ctx *c, Eng *g, uint32_t op) {
    const Out *o = 0;
    uint32_t n = c->cb(c->rs, op, &o);
    for (uint32_t k = 0; k < n; k++) emit(c, g, o[k].slot, o[k].v, o[k].delay);
}
/* a port without a net reads NIL */
#define R(n) ((n) == NOS ? NILV : c->val[n])
