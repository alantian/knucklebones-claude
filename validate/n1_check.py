#!/usr/bin/env python3
"""Independent cross-check of the 1-column Knucklebones solve.

Implements the rules from scratch (plain dicts/tuples, float64 value
iteration) and compares every state value against the Rust solver's CSV
export. Shares NO code or table layout with the Rust implementation.
"""
import itertools
import sys

def score(col):
    return sum(v * col.count(v) ** 2 for v in set(col))

def all_columns():
    cols = []
    for k in range(4):
        cols += [tuple(sorted(c)) for c in itertools.combinations_with_replacement(range(1, 7), k)]
    return cols

def main(csv_path):
    cols = all_columns()
    assert len(cols) == 84
    states = [
        (a, b)
        for a in cols
        for b in cols
        if not (set(a) & set(b))
    ]
    assert len(states) == 3067

    # value iteration, mover-perspective; terminal when mover column reaches 3
    V = {s: 0.5 for s in states}

    def update(s):
        a, b = s
        tot = 0.0
        for v in range(1, 7):
            na = tuple(sorted(a + (v,)))
            nb = tuple(x for x in b if x != v)
            if len(na) == 3:
                sa, sb = score(na), score(nb)
                val = 1.0 if sa > sb else (0.5 if sa == sb else 0.0)
            else:
                val = 1.0 - V[(nb, na)]
            tot += val
        return tot / 6.0

    live = [s for s in states if len(s[0]) < 3 and len(s[1]) < 3]
    for it in range(10000):
        delta = 0.0
        for s in live:
            nv = update(s)
            delta = max(delta, abs(nv - V[s]))
            V[s] = nv
        if delta < 1e-13:
            print(f"python N=1 VI converged in {it+1} sweeps; V(empty)={V[((), ())]:.10f}")
            break
    else:
        sys.exit("python VI did not converge")

    # compare with Rust export
    def parse(cs):
        return () if cs == "-" else tuple(sorted(int(c) for c in cs))

    n = 0
    maxdiff = 0.0
    for line in open(csv_path):
        astr, bstr, val = line.strip().split(";")
        s = (parse(astr), parse(bstr))
        if len(s[0]) == 3 or len(s[1]) == 3:
            continue  # terminal/unreachable: Rust leaves init value
        maxdiff = max(maxdiff, abs(V[s] - float(val)))
        n += 1
    print(f"compared {n} states: max |python - rust| = {maxdiff:.3e}")
    assert maxdiff < 2e-6, "MISMATCH"
    print("N=1 CROSS-CHECK PASSED")

if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "data/v1.csv")
