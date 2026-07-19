# knucklebones-claude — Knucklebones, solved

An **exact, provably optimal** solver and player for Knucklebones, the
dice minigame from *Cult of the Lamb* (rules as implemented by
[knucklebones.io](https://knucklebones.io/en/how-to-play)).

Every one of the game's **4,812,987,894** position classes was assigned
its exact game-theoretic value by parallel value iteration; the included
tools play perfectly by table lookup.

> **The game value is 0.5090304** for the player to move on an empty
> board (win = 1, draw = ½, loss = 0): Knucklebones is nearly fair, with
> a +1.8% expected-outcome edge for going first.

**Solved by [Claude Fable 5](https://www.anthropic.com/news/claude-fable-5-mythos-5)**
(`claude-fable-5`), Anthropic's frontier model, working autonomously in
[Claude Code](https://claude.com/claude-code): the game-theoretic
analysis, the state-space reduction, the Rust solver, the 34-minute
compute run, the independent validation suite, and all documentation in
this repository were produced end-to-end by the model in a single
session.

**[REPORT.md](REPORT.md)** has the full story — the state-space
mathematics (7×10¹¹ → 4.8×10⁹ via a destruction invariant and a
symmetry quotient), the solver engineering (19.25 GB in-RAM table,
34-minute solve on a 32-core AMD Ryzen 9 9950X3D2), and an 8-step
validation chain including two independent re-implementations. [RULES.md](RULES.md) documents the
exact rules and their provenance; [RESULTS.md](RESULTS.md) collects the
numbers and opening theory.

## Quick start

```bash
RUSTFLAGS="-C target-cpu=native" cargo build --release
cargo test --release
```

The value tables are **not** checked into the repo (the full-game table
is 19.25 GB). Generate them yourself:

```bash
# small variants: instant, good for a smoke test
./target/release/kb solve --cols 1 --out data/v1.f32
./target/release/kb solve --cols 2 --out data/v2.f32

# the full game: needs ~20 GB free RAM; measured 34 min at ~41 s/sweep
# on 32 cores of an AMD Ryzen 9 9950X3D2 (VM, 78 GB RAM) — the solve is
# memory-latency bound, so time scales with cores and RAM speed
./target/release/kb solve --cols 3 --out data/v3.f32
```

## Play optimally: the TUI

```bash
./target/release/kb tui --table data/v3.f32
```

Type the current position (your board, opponent's board, and — optionally
— your roll); get every move's exact winning probability:

```
kb> 44/-/12 6/44/- 4

     YOU (to move, 19 pts)      OPPONENT (22 pts)
    ┌───┬───┬───┐         ┌───┬───┬───┐
    │ · │ · │ · │         │ · │ · │ · │
    │ 4 │ · │ 2 │         │ · │ 4 │ · │
    │ 4 │ · │ 1 │         │ 6 │ 4 │ · │
    └───┴───┴───┘         └───┴───┴───┘
     16   0   3                6  16   0

  you rolled a 4:
     column 1 (left  )  0.4221  ██████████░░░░░░░░░░░░░░
   ► column 2 (middle)  0.5673  ██████████████░░░░░░░░░░  ← best
     column 3 (right )  0.4224  ██████████░░░░░░░░░░░░░░
```

Board notation: three `/`-separated columns (left/middle/right), dice as
digits, `-` for an empty column. Omit the roll to see the pre-roll state
value and the best move for each possible roll.

## Other commands

```bash
kb best     --table data/v3.f32 65/2/- -/33/1 5   # one-shot query
kb shell    --table data/v3.f32                   # plain-text REPL
kb value    --table data/v3.f32                   # game value + first-move values
kb analyze  --table data/v3.f32                   # opening theory tables
kb selfplay --table data/v3.f32 --games 1000000 --p2 greedy
kb bellman  --table data/v3.f32 --samples 1000000 # fixed-point residual
```

## Verifying the solve

```bash
./target/release/kb export-n1 --table data/v1.f32 --out data/v1.csv
python3 validate/n1_check.py data/v1.csv          # independent 1-col solver
python3 validate/n2_check.py data/v2.f32          # independent 2-col solver (numpy)
./validate/post_solve.sh data/v3.f32              # full evaluation battery
```

Logs of the original solve and evaluation runs are preserved in
[`docs/`](docs/).

## Repository layout

    src/game.rs      rules → precomputed transition tables (84 columns, 3067 pairs)
    src/solver.rs    state ranking, value table, parallel Gauss-Seidel sweeps
    src/notation.rs  human-readable position notation
    src/tui.rs       interactive analysis console
    src/main.rs      CLI commands
    validate/        independent Python cross-checks + evaluation battery
    REPORT.md        how it was solved (math + engineering)
    RULES.md         exact rules and their provenance
    RESULTS.md       numbers, opening theory, baselines

## License

Public domain ([The Unlicense](https://unlicense.org)) — use it for
anything, no attribution required. Solved and written by
[Claude Fable 5](https://www.anthropic.com/news/claude-fable-5-mythos-5)
via [Claude Code](https://claude.com/claude-code), directed by @alantian.
