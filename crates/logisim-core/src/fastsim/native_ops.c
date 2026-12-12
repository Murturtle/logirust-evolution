/* ---- components evaluated in C (fastsim.rs eval_op; parameters laid out by native.rs) ----
 * A component whose inputs need the general code (an adder or comparator with undefined
 * inputs) is evaluated by Rust through `callback`, exactly like any component without a kernel.
 */
enum { K_CB, K_SUBOUT, K_PIN, K_CLOCK, K_GATE, K_NOT, K_BUF, K_CTL, K_MUX, K_EXT, K_REG, K_FF,
       K_CMP, K_ADD, K_SUB, K_SHIFT, K_DEC };
#define EMIT(s, v, d) do { uint32_t s_ = (s); if (s_ != NOS) emit(c, g, s_, (v), (d)); } while (0)
#define GATE_DELAY 1
#define PLEX_DELAY 3
#define REG_DELAY 8
#define FF_DELAY 5

/* (_, St::SubOut) */
AI void k_subout(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    EMIT(p[1], R(p[0]), 1);
}

/* Pin.propagate */
AI void k_pin(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    int32_t w = (int32_t)p[3];
    V own = R(p[0]);
    if (p[5]) {
        V v = R(p[1]);
        if (veq(v, NILV)) v = vunknown(w);
        VST(st[0], v);
    }
    V it = st[0];
    V d = veq(it, NILV) ? vunknown(w) : (p[4] == 1 ? vpull(it, TV) : (p[4] == 2 ? vpull(it, FV) : it));
    if (!veq(d, own)) EMIT(p[2], d, 1);
}

/* Clock.propagate */
AI void k_clock(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    V s = st[0];
    if (!veq(R(p[0]), s)) EMIT(p[1], s, 1);
}

/* gates::propagate */
AI void k_gate(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    V r;
    uint32_t n = p[6];
    if (p[5]) {
        r = verror((int32_t)p[1]);
    } else {
        V in[64];
        for (uint32_t k = 0; k < n; k++) {
            V x = R(p[7 + 2 * k]);
            in[k] = p[8 + 2 * k] ? vnot(x) : x;
        }
        switch (p[2]) {
        case 0: r = in[0]; for (uint32_t k = 1; k < n; k++) r = vand(r, in[k]); break;
        case 1: r = in[0]; for (uint32_t k = 1; k < n; k++) r = vor(r, in[k]); break;
        case 2: r = in[0]; for (uint32_t k = 1; k < n; k++) r = vxor(r, in[k]); break;
        default: r = exactly_one(in, (int)n); break;
        }
        if (p[3]) r = vnot(r);
        r = pull_output(r, (int)p[4]);
    }
    EMIT(p[0], r, GATE_DELAY);
}

/* gates::not_propagate */
AI void k_not(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    EMIT(p[1], pull_output(vnot(repair(R(p[0]), (int32_t)p[2], 0, c->gue)), (int)p[3]), GATE_DELAY);
}

/* buffers::buffer_propagate */
AI void k_buf(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    EMIT(p[1], repair(R(p[0]), (int32_t)p[2], (int)p[3], c->gue), GATE_DELAY);
}

/* buffers::ctl_propagate */
AI void k_ctl(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    int32_t w = (int32_t)p[3];
    V ctl = R(p[1]);
    V o;
    if (veq(ctl, TV)) { V in = R(p[0]); o = p[4] ? vnot(in) : in; }
    else if (veq(ctl, EV)) o = verror(w);
    else if ((veq(ctl, UV) || veq(ctl, NILV)) && c->gue) o = verror(w);
    else o = vunknown(w);
    EMIT(p[2], o, GATE_DELAY);
}

/* plexers::mux_output */
AI void k_mux(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    int32_t w = (int32_t)p[1];
    uint32_t inputs = p[7];
    V en = p[2] ? R(p[3]) : TV;
    V out;
    if (veq(en, FV)) {
        V base = p[6] ? FV : UV;
        out = w == 1 ? base : (w <= 0 ? NILV : vcreate(w, 0, p[6] ? 0 : -1, 0));
    } else if (veq(en, EV) && p[4]) {
        out = verror(w);
    } else {
        V sel = R(p[5]);
        if (vfully(sel)) {
            int32_t idx = (int32_t)vlong(sel);
            out = (idx >= 0 && (uint32_t)idx < inputs) ? R(p[8 + idx]) : verror(w);
        } else if (sel.e != 0) {
            out = verror(w);
        } else {
            out = vunknown(w);
        }
    }
    EMIT(p[0], out, PLEX_DELAY);
}

/* misc::extender_propagate */
AI void k_ext(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    V x = R(p[0]);
    V ext;
    switch (p[4]) {
    case 0: ext = FV; break;
    case 1: ext = TV; break;
    case 2: ext = x.w > 0 ? vget(x, x.w - 1) : EV; break;
    default: { V e = R(p[1]); ext = e.w != 1 ? EV : e; break; }
    }
    EMIT(p[2], vextend(x, (int32_t)p[3], ext), 1);
}

/* register::propagate */
AI void k_reg(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    int32_t w = (int32_t)p[5];
    V cur = st[0], last = st[1];
    if (cur.w < 0) { cur = vknown(w, 0); last = FV; }
    int trig = update_clock(&last, R(p[0]), (int)p[6]);
    if (veq(R(p[1]), TV)) cur = vknown(w, 0);
    else if (trig && !veq(R(p[2]), FV)) cur = R(p[3]);
    VST(st[0], cur);
    VST(st[1], last);
    EMIT(p[4], cur, REG_DELAY);
}

/* the FlipFlop branch of eval_op, FfKind::compute_value */
AI void k_ff(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    V cur = st[0], last = st[1];
    int trig = update_clock(&last, R(p[1]), (int)p[8]);
    V reset = R(p[2]), preset = R(p[3]);
    if (veq(reset, TV)) cur = FV;
    else if (veq(preset, TV)) cur = TV;
    else if (trig) {
        V i0 = R(p[4]), i1 = R(p[5]), nv;
        switch (p[0]) {
        case 0: nv = i0; break;
        case 1: { V cc = veq(cur, UV) ? FV : cur; nv = veq(i0, TV) ? vnot(cc) : cc; break; }
        case 2:
            nv = UV;
            if (veq(i0, FV)) { if (veq(i1, FV)) nv = cur; else if (veq(i1, TV)) nv = FV; }
            else if (veq(i0, TV)) { if (veq(i1, FV)) nv = TV; else if (veq(i1, TV)) nv = vnot(cur); }
            break;
        default:
            nv = UV;
            if (veq(i0, FV)) { if (veq(i1, FV)) nv = cur; else if (veq(i1, TV)) nv = FV; }
            else if (veq(i0, TV)) { if (veq(i1, FV)) nv = TV; else if (veq(i1, TV)) nv = EV; }
            break;
        }
        if (veq(nv, TV) || veq(nv, FV)) cur = nv;
    }
    VST(st[0], cur);
    VST(st[1], last);
    EMIT(p[6], cur, FF_DELAY);
    EMIT(p[7], vnot(cur), FF_DELAY);
}

/* comparator_fast (fastsim.rs) */
AI void k_cmp(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    V x = R(p[0]), y = R(p[1]);
    int32_t w = x.w;
    if (w <= 0 || w != y.w || !vfully(x) || !vfully(y)) { callback(c, g, i); return; }
    int ord;
    if (p[6]) {
        int sh = 64 - w;
        int64_t xs = (int64_t)((uint64_t)x.v << sh) >> sh, ys = (int64_t)((uint64_t)y.v << sh) >> sh;
        ord = xs < ys ? -1 : (xs > ys ? 1 : 0);
    } else {
        uint64_t m = w == 64 ? ~(uint64_t)0 : (((uint64_t)1 << w) - 1);
        uint64_t xu = (uint64_t)x.v & m, yu = (uint64_t)y.v & m;
        ord = xu < yu ? -1 : (xu > yu ? 1 : 0);
    }
    int32_t d = (int32_t)p[5];
    EMIT(p[2], ord > 0 ? TV : FV, d);
    EMIT(p[3], ord == 0 ? TV : FV, d);
    EMIT(p[4], ord < 0 ? TV : FV, d);
}

/* arith::compute_sum for fully defined inputs */
/* arith::compute_sum */
AI void compute_sum(int32_t w, V a, V b, V ci, V *sum, V *co) {
    if (veq(ci, UV) || veq(ci, NILV)) ci = FV;
    if (vfully(a) && vfully(b) && vfully(ci)) {
        int64_t ax = vlong(a), bx = vlong(b), cx = vlong(ci), s = ax + bx + cx;
        if (w == 64) {
            int64_t mask = ~((int64_t)1 << 63);
            int al = ax < 0, bl = bx < 0;
            int cl = ((ax & mask) + (bx & mask) + cx) < 0;
            *co = ((al && bl) || (al && cl) || (bl && cl)) ? TV : FV;
        } else {
            *co = ((s >> (w & 63)) & 1) == 0 ? FV : TV;
        }
        *sum = vknown(w, s);
        return;
    }
    /* the bit by bit loop, then Value::from_bits */
    int64_t E = 0, U = 0, T = 0;
    V carry = ci;
    for (int32_t k = 0; k < w; k++) {
        int64_t m = shl(1, k);
        if (veq(carry, EV)) E |= m;
        else if (veq(carry, UV)) U |= m;
        else {
            V ab = vget(a, k), bb = vget(b, k);
            if (veq(ab, EV) || veq(bb, EV)) { E |= m; carry = EV; }
            else if (veq(ab, UV) || veq(bb, UV)) { U |= m; carry = UV; }
            else {
                int s = veq(ab, TV) + veq(bb, TV) + veq(carry, TV);
                if (s & 1) T |= m;
                carry = s >= 2 ? TV : FV;
            }
        }
    }
    *sum = from_planes(w, E, U, T);
    *co = carry;
}
/* the Adder branch of eval_op (arith::compute_sum) */
AI void k_add(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    int32_t w = (int32_t)p[5];
    V sum, co;
    compute_sum(w, R(p[0]), R(p[1]), R(p[2]), &sum, &co);
    EMIT(p[3], sum, w + 2);
    EMIT(p[4], co, w + 2);
}
/* arith::propagate, Subtractor */
AI void k_sub(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    int32_t w = (int32_t)p[5];
    V b_in = R(p[2]);
    if (veq(b_in, UV) || veq(b_in, NILV)) b_in = FV;
    V out, bout;
    compute_sum(w, R(p[0]), vnot(R(p[1])), vnot(b_in), &out, &bout);
    EMIT(p[3], out, w + 4);
    EMIT(p[4], vnot(bout), w + 4);
}
/* Java `long >>> n` and `long >> n` (count masked to 6 bits) */
AI int64_t ushr(int64_t v, int32_t n) { return (int64_t)((uint64_t)v >> (n & 63)); }
AI int64_t sshr(int64_t v, int32_t n) { return v >> (n & 63); }
/* arith::shift; kinds: 0 logical left, 1 logical right, 2 arithmetic right, 3 roll left,
 * 4 roll right */
AI V shift_value(int32_t bits, int kind, V vx, V vd) {
    if (!(vfully(vd) && vx.w == bits)) return verror(bits);
    int32_t d = (int32_t)vlong(vd);
    if (d == 0) return vx;
    if (vfully(vx)) {
        int64_t x = vlong(vx), y;
        switch (kind) {
        case 1: y = ushr(x, d); break;
        case 2:
            if (d >= bits) d = bits - 1;
            y = sshr(x, d) | sshr(shl(x, 64 - bits), 64 - bits + d);
            break;
        case 4:
            if (d >= bits) d -= bits;
            y = ushr(x, d) | shl(x, bits - d);
            break;
        case 3:
            if (d >= bits) d -= bits;
            y = shl(x, d) | ushr(x, bits - d);
            break;
        default: y = shl(x, d); break;
        }
        return vknown(bits, y);
    }
    /* the per-bit path, on the three planes (bits n.. of each plane are 0) */
    int32_t n = bits;
    int64_t P[3] = {vx.e & wmask(n), vx.u & wmask(n), vx.v & wmask(n)}, Q[3];
    if (d < 0) d = 0;
    for (int k = 0; k < 3; k++) {
        int64_t x = P[k], top = (x >> ((n - 1) & 63)) & 1;
        switch (kind) {
        case 1: if (d >= n) d = n; Q[k] = d >= 64 ? 0 : ushr(x, d); break;
        case 2:
            if (d >= n) d = n;
            Q[k] = (d >= 64 ? 0 : ushr(x, d)) | (top ? (wmask(n) & ~wmask(n - d)) : 0);
            break;
        case 4: {
            int32_t dd = d >= n ? d - n : d;
            Q[k] = dd == 0 ? x : ((ushr(x, dd) | shl(x, n - dd)) & wmask(n));
            break;
        }
        case 3: {
            int32_t dd = d >= n ? d - n : d;
            Q[k] = dd == 0 ? x : ((shl(x, dd) | ushr(x, n - dd)) & wmask(n));
            break;
        }
        default: if (d >= n) d = n; Q[k] = d >= 64 ? 0 : (shl(x, d) & wmask(n)); break;
        }
    }
    return from_planes(n, Q[0], Q[1], Q[2]);
}
AI void k_shift(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)st;
    int32_t w = (int32_t)p[3];
    {
        /* a roll by 2 widths or more panics in Rust (slice bounds): leave it to Rust */
        V x = R(p[0]), d = R(p[1]);
        if ((p[4] == 3 || p[4] == 4) && !vfully(x) && vfully(d) && x.w == w && vlong(d) != 0
            && (int64_t)(int32_t)vlong(d) >= 2 * (int64_t)w) { callback(c, g, i); return; }
    }
    EMIT(p[2], shift_value(w, (int)p[4], R(p[0]), R(p[1])), w * 3);
}
/* plexers::propagate, Decoder and Demultiplexer:
 * [demux, data width, tristate, enable, en_net, enable connected, sel_net, disabled_zero,
 *  data_net, inputs, then the output slots] */
AI void k_dec(Ctx *c, Eng *g, uint32_t i, const uint32_t *p, V *st) {
    (void)i; (void)st;
    int demux = (int)p[0];
    int32_t w = demux ? (int32_t)p[1] : 1;
    uint32_t inputs = p[9];
    V en = p[3] ? R(p[4]) : TV;
    V others = demux ? (p[2] ? vunknown(w) : vknown(w, 0)) : (p[2] ? UV : FV);
    int32_t out_index = -1;
    V out = NILV;
    if (veq(en, FV)) {
        V base = p[7] ? FV : UV;
        others = w == 1 ? base : (w <= 0 ? NILV : vcreate(w, 0, p[7] ? 0 : -1, 0));
    } else if (veq(en, EV) && p[5]) {
        others = verror(w);
    } else {
        V sel = R(p[6]);
        if (vfully(sel)) {
            out_index = (int32_t)vlong(sel);
            out = demux ? R(p[8]) : TV;
        } else if (sel.e != 0) {
            others = verror(w);
        } else {
            others = vunknown(w);
        }
    }
    for (uint32_t k = 0; k < inputs; k++) EMIT(p[10 + k], (int32_t)k == out_index ? out : others, PLEX_DELAY);
}

AI void run_op(Ctx *c, Eng *g, uint32_t i) {
    const uint32_t *p = c->par + c->opp[i];
    V *st = c->st + 2 * (size_t)i;
    switch (c->opk[i]) {
    case K_SUBOUT: k_subout(c, g, i, p, st); break;
    case K_PIN: k_pin(c, g, i, p, st); break;
    case K_CLOCK: k_clock(c, g, i, p, st); break;
    case K_GATE: k_gate(c, g, i, p, st); break;
    case K_NOT: k_not(c, g, i, p, st); break;
    case K_BUF: k_buf(c, g, i, p, st); break;
    case K_CTL: k_ctl(c, g, i, p, st); break;
    case K_MUX: k_mux(c, g, i, p, st); break;
    case K_EXT: k_ext(c, g, i, p, st); break;
    case K_REG: k_reg(c, g, i, p, st); break;
    case K_FF: k_ff(c, g, i, p, st); break;
    case K_CMP: k_cmp(c, g, i, p, st); break;
    case K_ADD: k_add(c, g, i, p, st); break;
    case K_SUB: k_sub(c, g, i, p, st); break;
    case K_SHIFT: k_shift(c, g, i, p, st); break;
    case K_DEC: k_dec(c, g, i, p, st); break;
    default: callback(c, g, i); break;
    }
}
