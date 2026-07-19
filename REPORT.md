# Solving Knucklebones: mathematics and engineering

This report documents how Knucklebones — the dice minigame from *Cult of
the Lamb*, as implemented by knucklebones.io — was solved exactly: every
one of its 4,812,987,894 reachable position classes was assigned its
game-theoretic value, yielding a provably optimal policy. The headline
result:

> **V(empty board, player to move) = 0.5090304** on the scale win = 1,
> draw = ½, loss = 0. Knucklebones is nearly fair, with a +1.8%
> expected-outcome edge for the first player.

Contents: §1 rules, §2 formulation, §3 state-space mathematics,
§4 indexing, §5 the solving algorithm, §6 engineering, §7 validation,
§8 results, §9 reproduction.

---

## 1. The game

Two players own 3×3 boards (3 columns × 3 slots). The mover rolls a fair
d6, sees it, and stacks it in one of their non-full columns. Placing value
*v* in column *i* **destroys** every die of value *v* in the opponent's
column *i*. A column containing count *c* of value *v* scores *v·c²*
(so 6,6,6 = 54); a board scores the sum of its columns. The game ends the
moment the placing player's board reaches 9 dice; the higher total wins,
equal totals draw.

These rules were verified directly against the JavaScript game engine
served by knucklebones.io (see `RULES.md` for the extracted code
evidence — `T2`/`P2` scoring, `removeDice` filtering, `areColumnsFilled`
end condition).

## 2. Formulation

Knucklebones is a finite two-player zero-sum stochastic game with perfect
information: both boards are visible and the die is seen *before* the
placement decision; the only uncertainty is future rolls. Such games have
a well-defined value achieved by deterministic stationary policies.

Define, for every state *s* from the perspective of the player about to
roll,

    U(s) = P(mover wins) + ½ P(draw)   under optimal play by both sides.

With uniform rolls and the role swap after each move, U satisfies the
Bellman (negamax) equation

    U(s) = (1/6) Σ_{v=1}^{6}  max_{legal column c}  Q(s, v, c)

    Q(s, v, c) = ⎧ 1 / ½ / 0        if placing v in c fills the mover's
                 ⎨                   board (win / tie / loss on totals),
                 ⎩ 1 − U(s′)         otherwise, s′ = successor viewed by
                                     the opponent, who moves next.

The zero-sum symmetry (my value = 1 − yours) is what lets a *single*
table serve both players — "whose turn it is" is folded into the state's
orientation rather than stored alongside it.

Maximizing U is exactly maximizing win probability with draws counted
half — the standard game-value objective. (A different objective, e.g.
expected score margin, would be equally solvable but defines a slightly
different policy.)

## 3. State-space mathematics

The art of this solve is entirely in making the state space small enough
to tabulate. Four steps take it from 7×10¹¹ to 4.8×10⁹ — about **146×**.

### 3.1 Columns are multisets (84)

Nothing in the rules depends on the order of dice within a column:
scoring reads counts, destruction removes by value, placement appends.
A column is therefore a multiset of size k ≤ 3 over {1..6}:

    Σ_{k=0}^{3} C(6+k−1, k) = 1 + 6 + 21 + 56 = 84.

A naive state — two boards of three columns plus a turn bit — would be
84⁶ × 2 ≈ 7.03×10¹¹.

### 3.2 The disjointness invariant (84² → 3067 per facing pair)

**Claim.** At every point in the game, the mover's column *i* and the
opponent's column *i* contain disjoint sets of values.

**Proof.** A value *v* only appears in a column by having been placed
there, and the same placement deletes all *v*'s from the facing column.
So after any move the moved value exists on one side only; every earlier
value's disjointness is untouched (destruction only removes). Induction
over the move sequence. ∎

This couples facing columns into a single unit — legal *pairs*. Counting
them: classify the mover's column by support size *s*; the opponent's
column must then avoid those *s* values, leaving multisets of size ≤ 3
over 6−s values. With g(s) = #columns of support size exactly s and
f(n) = #multisets of size ≤ 3 over n values:

    s:      0    1    2    3
    g(s):   1   18   45   20      (per support {v}: {v},{vv},{vvv} → 3·6 = 18, etc.)
    f(6−s): 84  56   35   20

    Σ g(s)·f(6−s) = 84 + 1008 + 1575 + 400 = **3067**

versus 84² = 7056 unconstrained. More important than the count: the
*pair* becomes the atomic state component, because column *i* never
interacts with any column j ≠ i.

### 3.3 Folding the turn bit

States are always stored from the mover's perspective (§2). Each pair is
(my column, their column); the `flip` involution swaps sides of every
pair when roles change. This halves the space relative to
boards + turn-bit.

### 3.4 Column-permutation symmetry (÷ ~6)

The rules never mention a column index except to match it across boards,
so relabeling columns — simultaneously on both boards — is a game
isomorphism. A state is thus an unordered **multiset of 3 pairs**:

    C(3067 + 3 − 1, 3) = C(3069, 3) = **4,812,987,894**.

### 3.5 Summary

| representation                          | states      |
|-----------------------------------------|-------------|
| 2 boards × turn bit                     | 7.03×10¹¹   |
| disjoint pairs, ordered columns, folded | 3067³ ≈ 2.88×10¹⁰ |
| + column-permutation quotient           | **4.81×10⁹** |

At 4 bytes per state the value table is 19.25 GB — in-RAM on a 78 GB
machine.

## 4. Perfect indexing: the combinatorial number system

A hash map at this scale is out of the question; the multiset must map
bijectively onto 0..C(3069,3)−1 in O(1). Sort the pair ids
p₁ ≤ p₂ ≤ p₃ and rank in colexicographic order:

    rank(p₁,p₂,p₃) = C(p₃+2, 3) + C(p₂+1, 2) + C(p₁, 1).

Each term counts the multisets strictly smaller in colex order at that
coordinate; the formula is the k=3 instance of the classic combinatorial
number system for multisets. Two properties make it ideal here:

- **O(1) both ways**: ranking is two table lookups (precomputed
  binomials) plus a 3-element sort; unranking is three binary searches
  (needed only for sampled residual checks, never in the hot loop).
- **Sequential enumeration**: iterating `for p₃ { for p₂ ≤ p₃ { for
  p₁ ≤ p₂ }}` visits ranks 0,1,2,… consecutively, so the sweep never
  computes ranks for the states it updates — only for their successors.

A unit test walks the enumeration for all three board sizes and asserts
rank sequentiality, permutation invariance and unrank∘rank = id.

## 5. The solving algorithm

### 5.1 Why value iteration, not backward induction

Destruction can *revisit* states: A places a 5, B places a 5 in the
facing column (destroying A's), A places another 5 (destroying B's) — a
cycle. The state graph is not a DAG, so no topological order exists and
single-pass backward induction is impossible. Instead we iterate the
Bellman operator to its fixed point.

### 5.2 Is the fixed point the game value?

Cycles raise a real theoretical question: if both players could force
infinite play with positive probability, the Bellman operator could
admit multiple fixed points and "the" value would need a convention for
never-ending games. Two facts settle this:

- Prolonging the game requires an unbroken supply of exact-value,
  exact-column destructions against uniformly random rolls; the game
  terminates with probability 1 under any strategy pair, which implies
  the operator has a unique fixed point.
- Empirically: solving the 2-column game from constant initializations
  0.0, 0.5 and 1.0 produced tables agreeing to ≤ 1.3×10⁻⁶ (f32 noise)
  on every reachable state. The same check is implied for the full game
  by the final Bellman residual (§7).

### 5.3 Asynchronous Gauss-Seidel with alternating sweeps

The solver runs in-place updates (Gauss-Seidel: a state's new value is
visible to later updates in the same sweep) with 32 threads writing the
shared table through relaxed atomics — "asynchronous VI", whose
convergence to the same fixed point is classical. Sweep direction
alternates: ascending rank order roughly follows *decreasing* dice count
in the successor direction, descending order the reverse; alternating
moves information both along "dice added" edges and back along "dice
destroyed" edges.

Convergence of the full game, max |ΔU| per sweep:

    sweep 10: 3.4×10⁻¹     sweep 30: 7.6×10⁻⁴
    sweep 20: 1.5×10⁻²     sweep 40: 2.7×10⁻⁵     sweep 50: 6.9×10⁻⁷ ✓

a clean geometric tail (~0.70/sweep), 50 sweeps to tolerance 10⁻⁶.
(The Jacobi variant used by the independent Python validator needed 95
sweeps on the 2-column game versus Gauss-Seidel's 31 — in-place updates
roughly triple the effective propagation speed.)

## 6. Engineering for throughput

One sweep is 4.81×10⁹ Bellman updates, each examining up to 6 rolls × 3
columns. The design goal: make everything free except the irreducible
random reads of successor values.

- **Transition micro-tables.** All rules are precomputed at the pair
  level in `src/game.rs`: `place[3067][6]` (add die + destroy),
  `flip[3067]`, per-pair sizes and scores. A few hundred KB —
  cache-resident. The hot loop contains no game logic, only lookups.
- **Running rank.** The triangular loop nest visits states in rank
  order with a counter; per successor, ranking costs a 3-sort plus two
  binomial lookups (§4).
- **Hoisting.** Everything depending only on (p₂,p₃) — partial dice
  counts, partial scores, flips, rank bases — is computed once per
  inner loop entry.
- **Terminals at the parent.** If the mover's board has 8 dice, every
  placement ends the game; the payoff is computed from precomputed
  score sums with no table access. States that are already full (or
  have a full opponent — unreachable) are skipped by two compares.
- **Parallel partition.** Threads own contiguous ranges of the outer
  coordinate p₃, balanced by the exact per-p₃ state count
  (p₃+1)(p₃+2)/2, so all 32 threads finish within seconds of each
  other.
- **Value storage.** f32 bit patterns behind `AtomicU32` with relaxed
  ordering — on x86 these compile to plain loads/stores, making the
  racy-by-design asynchronous sweep also formally race-free.

**Performance accounting.** Per state ≈ 16 successor evaluations, each
one random 4-byte read from a 19.25 GB array — pure DRAM latency, no
locality. Measured: ~41 s/sweep = 117M state-updates/s ≈ 1.9×10⁹ random
gathers/s across 32 cores, i.e. each core sustains ~6 outstanding cache
misses — about what an out-of-order core extracts from the independent
loads across rolls and columns. Total solve: 50 sweeps, **34 minutes**,
~4×10¹² successor evaluations.

## 7. Validation chain

1. **Rules provenance**: mechanics extracted from the site's own engine
   code, not from prose (`RULES.md`).
2. **Unit tests**: enumeration counts (84 / 3067 / C(3069,3)), official
   scoring examples, destruction behavior, closure of the transition
   tables, rank bijectivity, notation round-trips.
3. **Independent 1-column solver** (`validate/n1_check.py`): rules
   re-implemented from scratch in Python (dicts, float64); all values
   match the Rust table to 6.7×10⁻⁸.
4. **Independent 2-column solver** (`validate/n2_check.py`): numpy
   Jacobi float64 iteration, different algorithm variant; all 2,023,751
   reachable values match to 8.0×10⁻⁷.
5. **Fixed-point uniqueness**: 2-column solves from inits 0.0/0.5/1.0
   agree to ≤ 1.3×10⁻⁶ on reachable states.
6. **Full-game fixed point**: Bellman residual over 3M sampled states:
   max 1.8×10⁻⁷ (f32 rounding) — the table satisfies its own equation.
7. **Self-play consistency**: 5M optimal-vs-optimal games average
   0.50909 ± 0.00022 versus the computed 0.5090304.
8. **Dominance**: optimal scores ~0.74 vs a greedy score-swing
   maximizer and ~0.82–0.84 vs random, from either seat.

## 8. Results

**Game value.** V(empty) = 0.5090304. Reduced variants: 1-column
0.6510248, 2-column 0.5274858 — the first-mover edge shrinks as the
board widens (more room to answer threats).

**Openings.** First-move value by roll (any column — they're symmetric):

    roll:   1       2       3       4       5       6
    value:  0.4739  0.4950  0.5080  0.5181  0.5262  0.5330

Opening with a 1 leaves the first player *below* 50%.

**Second-move theory.** Answering P1's opener r1 with roll r2: place
facing (same column, F) or in a fresh column (E):

    r1\r2   1  2  3  4  5  6
      1     E  F  F  F  F  F
      2     E  F  F  F  F  F
      3     E  E  F  F  F  F
      4     E  E  F  F  F  F
      5     E  E  F  F  F  F
      6     E  E  F  F  F  F

Play 3+ facing — even a 3 against their 6; only 1s (and 2s against 3+)
prefer a fresh column.

**Optimality ≠ greed.** With `44/-/12` vs `6/44/-` and a rolled 4,
completing 4-4-4 (+20 points) and destroying the opponent's 4-4 (+20
swing) are identical in immediate score, but their values are 0.4221 vs
**0.5673**: destruction also cancels the opponent's triple threat while
keeping yours alive. The exact table quantifies tempo.

**Behavior under optimality.** Optimal-vs-optimal games last 28.2 plies
on average (greedy-vs-greedy: 22.6) — perfect play fights longer
destruction wars. Draws occur in only 1.86% of optimal games.

## 9. Reproduction

    RUSTFLAGS="-C target-cpu=native" cargo build --release
    cargo test --release                          # invariants & examples
    kb solve --cols 1 --out data/v1.f32 --tol 1e-7    # instant
    kb solve --cols 2 --out data/v2.f32               # seconds
    python3 validate/n1_check.py data/v1.csv          # (after export-n1)
    python3 validate/n2_check.py data/v2.f32
    kb solve --cols 3 --out data/v3.f32               # ~34 min on 32 cores,
                                                      # needs ~20 GB RAM
    kb tui --table data/v3.f32                        # play optimally

Hardware used: a Linux VM with 32 cores of an AMD Ryzen 9 9950X3D2
(1 thread/core) and 78 GB RAM. The solve is memory-latency bound; fewer
cores or slower RAM scale time roughly linearly. Logs of the
actual solve and evaluation runs are in `docs/`.
