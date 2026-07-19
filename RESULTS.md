# Knucklebones — solved: results

Solve: 4,812,987,894 states, value iteration to max-delta 6.9e-7,
50 sweeps × ~41 s on 32 threads (34 minutes total), table `data/v3.f32`
(19.25 GB, f32 per state). All numbers below are exact game values
(P(win) + ½·P(draw) for the side to move) up to f32 precision ~1e-6.

## Game value

**V(empty board, player to move) = 0.5090304.**

Knucklebones is nearly fair: the first player wins 50.90% of the
value under optimal play from both sides — a first-mover edge of +1.8%
in expected outcome. (Reduced variants: 1-column game 0.6510248,
2-column game 0.5274858 — the edge shrinks as the board grows.)

Optimal-vs-optimal play (5M simulated games): P1 wins 49.98%, draws
1.86%, loses 48.16%; mean 0.50909 ± 0.00022 — matches the computed value.
Games average 28.2 plies (destruction makes optimal games run long —
greedy games last only ~23).

## First move (empty board, any column — all equivalent)

| roll  | 1 | 2 | 3 | 4 | 5 | 6 |
|-------|---|---|---|---|---|---|
| value | 0.4739 | 0.4950 | 0.5080 | 0.5181 | 0.5262 | 0.5330 |

Rolling a 1 on the opening actually puts the first player *below* 50%.

## Second move theory

After P1 places r1, P2 (rolling r2) either plays **F**acing P1's die
(same column) or opens an **E**mpty column:

| r1\r2 | 1 | 2 | 3 | 4 | 5 | 6 |
|-------|---|---|---|---|---|---|
| **1** | E | F | F | F | F | F |
| **2** | E | F | F | F | F | F |
| **3** | E | E | F | F | F | F |
| **4** | E | E | F | F | F | F |
| **5** | E | E | F | F | F | F |
| **6** | E | E | F | F | F | F |

Rule of thumb: play 3+ facing the opponent's opener (even a 3 facing
their 6); only 1s — and 2s against a 3+ — prefer a fresh column.

## Strength vs baselines (1M games each side)

| matchup | mean outcome for optimal |
|---------|--------------------------|
| optimal vs greedy (optimal first) | 0.7383 |
| optimal vs greedy (greedy first)  | 0.7334 |
| optimal vs random (optimal first) | 0.8387 |
| optimal vs random (random first)  | 0.8116 |

(greedy = maximizes immediate score swing incl. destruction — a decent
human-like heuristic; optimal still takes ~74% against it.)

## Sample of what optimality looks like

Position: you have `44/-/12`, opponent has `6/44/-`, you roll a **4**.
Completing your triple (col 1 → 36 points, +20 swing) and destroying
their pair of 4s (col 2, also +20 swing) are *identical* in immediate
score — but the table says destroying is far better:

    column 1 (complete 444): 0.4221
    column 2 (destroy their 44): 0.5673   <- optimal
    column 3 (stack 124):    0.4224

Destroying also cancels the opponent's future triple-4 threat while
keeping your own triple threat alive — the kind of tempo consideration
the exact solution quantifies.

## Verification chain

1. Rules verified against knucklebones.io's own engine JS (RULES.md).
2. Rust unit tests: enumeration counts, scoring examples, destruction,
   rank bijectivity.
3. Independent Python reimplementations (no shared code): 1-column exact
   match to 7e-8; 2-column (2,023,751 reachable states, Jacobi float64)
   match to 8e-7.
4. Fixed-point uniqueness: solves from init 0.0/0.5/1.0 agree to f32
   noise — no ambiguity from destruction cycles (game ends w.p. 1).
5. Final table Bellman residual: max 1.8e-7 over 3M sampled states
   (pure f32 rounding) — the table is a true fixed point.
6. Self-play mean outcome equals the computed root value within
   Monte-Carlo error (0.50909 ± 0.00022 vs 0.5090304).

## Using the optimal policy

    ./target/release/kb tui   --table data/v3.f32     # interactive console
    ./target/release/kb best  --table data/v3.f32 <your-board> <opp-board> <roll>
    ./target/release/kb shell --table data/v3.f32     # plain REPL, one query/line

Board syntax: columns `/`-separated left/middle/right, dice as digits,
`-` = empty column (e.g. `65/2/-`). The recommended column maximizes
P(win)+½P(draw) — game-theoretically optimal play.
