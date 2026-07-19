#!/usr/bin/env python3
"""Independent cross-check of the 2-column Knucklebones solve.

Rebuilds the game (columns, pairs, transitions, terminal payoffs) from the
rules from scratch in numpy and runs synchronous (Jacobi) float64 value
iteration — a different algorithm variant from the Rust solver's
asynchronous Gauss-Seidel f32 sweeps. Compares all reachable state values
against the Rust table file. Also used to compare Rust tables solved from
different initializations on the reachable-state mask.

The only intentionally shared conventions (file-format spec, not logic):
column enumeration order (size-major, then lexicographic), pair
enumeration order (a-major), colex state ranking.
"""
import itertools
import sys
import numpy as np

def score(col):
    return sum(v * col.count(v) ** 2 for v in set(col))

def build():
    cols = []
    for k in range(4):
        cols += [tuple(sorted(c)) for c in itertools.combinations_with_replacement(range(1, 7), k)]
    col_id = {c: i for i, c in enumerate(cols)}
    pairs = [
        (a, b)
        for a in cols
        for b in cols
        if not (set(a) & set(b))
    ]
    assert len(pairs) == 3067
    pair_id = {p: i for i, p in enumerate(pairs)}
    P = len(pairs)

    flip = np.array([pair_id[(b, a)] for a, b in pairs], dtype=np.int64)
    msize = np.array([len(a) for a, b in pairs], dtype=np.int64)
    osize = np.array([len(b) for a, b in pairs], dtype=np.int64)
    mscore = np.array([score(list(a)) for a, b in pairs], dtype=np.int64)
    oscore = np.array([score(list(b)) for a, b in pairs], dtype=np.int64)
    place = np.full((P, 6), -1, dtype=np.int64)
    for i, (a, b) in enumerate(pairs):
        if len(a) < 3:
            for v in range(1, 7):
                na = tuple(sorted(a + (v,)))
                nb = tuple(x for x in b if x != v)
                place[i, v - 1] = pair_id[(na, nb)]
    return P, flip, msize, osize, mscore, oscore, place, pair_id

def main(rust_table, extra_tables):
    P, flip, msize, osize, mscore, oscore, place, pair_id = build()

    # states: p1 <= p2, colex rank = p2*(p2+1)/2 + p1
    p2s = np.repeat(np.arange(P, dtype=np.int64), np.arange(1, P + 1))
    p1s = np.concatenate([np.arange(k + 1, dtype=np.int64) for k in range(P)])
    NS = len(p1s)
    assert NS == P * (P + 1) // 2 == 4_704_778
    c2 = lambda p: p * (p + 1) // 2

    msum = msize[p1s] + msize[p2s]
    osum = osize[p1s] + osize[p2s]
    mtot = mscore[p1s] + mscore[p2s]
    otot = oscore[p1s] + oscore[p2s]
    live = (msum < 6) & (osum < 6)

    # successor arrays per (die d, action slot i): either terminal payoff
    # (is_term) or gather index into V
    idx = np.zeros((6, 2, NS), dtype=np.int64)
    term = np.zeros((6, 2, NS), dtype=np.float64)
    is_term = np.zeros((6, 2, NS), dtype=bool)
    legal = np.zeros((6, 2, NS), dtype=bool)
    slots = [p1s, p2s]
    for d in range(6):
        for i in range(2):
            mine = slots[i]
            other = slots[1 - i]
            q = place[mine, d]
            ok = q >= 0
            legal[d, i] = ok
            qq = np.where(ok, q, 0)
            fills = msum == 5
            ms = mtot - mscore[mine] + mscore[qq]
            os_ = otot - oscore[mine] + oscore[qq]
            term[d, i] = np.where(ms > os_, 1.0, np.where(ms == os_, 0.5, 0.0))
            is_term[d, i] = fills
            fa = flip[qq]
            fb = flip[other]
            lo = np.minimum(fa, fb)
            hi = np.maximum(fa, fb)
            idx[d, i] = c2(hi) + lo

    V = np.full(NS, 0.5)
    for it in range(100000):
        cand = np.where(is_term, term[:, :, :], 1.0 - V[idx])
        cand = np.where(legal, cand, -np.inf)
        Vn = cand.max(axis=1).mean(axis=0)
        Vn = np.where(live, Vn, 0.5)
        delta = np.abs(Vn - V).max()
        V = Vn
        if delta < 1e-13:
            e = pair_id[((), ())]
            print(f"python N=2 Jacobi VI converged in {it+1} sweeps; V(empty)={V[c2(e)+e]:.10f}")
            break
    else:
        sys.exit("did not converge")

    rust = np.fromfile(rust_table, dtype=np.float32).astype(np.float64)
    assert len(rust) == NS
    diff = np.abs(V - rust)[live].max()
    print(f"compared {int(live.sum())} live states: max |python - rust| = {diff:.3e}")
    assert diff < 2e-6, "MISMATCH"
    print("N=2 CROSS-CHECK PASSED")

    for path in extra_tables:
        other = np.fromfile(path, dtype=np.float32).astype(np.float64)
        d = np.abs(other - rust)[live].max()
        print(f"init-independence: max |{path} - {rust_table}| on live states = {d:.3e}")
        assert d < 2e-6, "FIXED POINT NOT UNIQUE?"
    if extra_tables:
        print("FIXED-POINT UNIQUENESS CHECK PASSED")

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2:])
