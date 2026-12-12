/* ---- FastSim::propagate; returns whether any op ran ---- */
int32_t lr_propagate(Ctx *c) {
    Eng *g = (Eng *)c->eng;
    uint64_t before = c->evals;
    uint32_t steps = 0;
    c->osc = 0;
    for (;;) {
        int64_t i;
        while ((i = pop(c)) >= 0) {
            c->evals++;
            run_op(c, g, (uint32_t)i);
        }
        uint64_t t;
        if (!wnext(g, &t)) break;
        wtake(g, t);
        g->now = t;
        steps++;
        if (steps > c->limit) {
            /* FastSim::oscillate */
            c->osc = 1;
            memset(c->bits, 0, (size_t)c->nwords * 8);
            c->lo = c->nwords;
            wclear(g);
            return 1;
        }
        for (uint32_t k = 0; k < g->nlist; k++) {
            uint32_t s = g->list[k].slot;
            g->queued[s]--;
            drive(c, g, s, g->list[k].v);
        }
    }
    return c->evals > before;
}
