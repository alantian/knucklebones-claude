# Knucklebones — exact rules used by this solver

Source of truth: the game engine shipped inside https://knucklebones.io's own
JS bundle (`main-*.js`), which implements the Cult of the Lamb minigame.
Extracted facts and the code evidence:

1. **Board**: each player has 3 columns ("left", "middle", "right") of up to
   3 dice (`MC=3, $u=3`; `addDice` throws if `columns[n].length>=3`).
2. **Turn**: the player to move gets a uniformly random die value 1..6
   (`ol() = b2(1,6)`), sees it, and places it in one of their non-full
   columns.
3. **Destruction**: after `r.addDice(dice, column)` the engine calls
   `o.removeDice(dice, column)` on the opponent, which is
   `columns[n].filter(r => r !== t)` — i.e. **all** opponent dice of that
   value in the **same column index** are removed.
4. **Scoring**: `score = Σ columns T2(col)` where
   `T2(col) = Σ_{distinct value v with count c} v * c²`
   (`P2(e,t) = e * t²` over the count map). So 6+6 in a column = 24,
   6+6+6 = 54, [5,5,2] = 22.
5. **Game end**: immediately after a placement, if the placer's board has 9
   dice (`r.areColumnsFilled()`), the game ends (`whoWins()`); otherwise the
   other player moves.
6. **Winner**: higher total score; equal totals is a tie
   ("It's a tie... Both players have N points!").

## Structural consequences used by the solver

- **Disjointness invariant**: whenever a value v enters column i of either
  side, all v's on the opposing column i are removed. Hence the two columns
  facing each other never share a value. Ordered column-vs-column pairs with
  disjoint supports: exactly **3067** (of 84×84 = 7056 unordered
  combinations).
- **Column symmetry**: rules never distinguish column indices (destruction
  is same-index), so any permutation applied to *both* boards at once leaves
  the game unchanged. A position (from the mover's perspective) is an
  unordered multiset of 3 pairs: C(3067+2, 3) = **4,812,987,894** states.
- **Cycles**: destruction can repeat states (e.g. both players alternately
  placing 5s in the same column), so the state graph is not acyclic and the
  solver must use value iteration to a fixed point rather than a single
  backward pass. Empirically the fixed point is unique (solves from
  initializations 0.0/0.5/1.0 agree to f32 precision), which corresponds to
  the game terminating with probability 1 under any pair of strategies.
