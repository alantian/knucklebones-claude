#!/bin/bash
# Full-game post-solve evaluation battery. Usage: post_solve.sh [table]
set -e
cd "$(dirname "$0")/.."
T=${1:-data/v3.f32}
KB=./target/release/kb

echo "=== analyze ==="
$KB analyze --table "$T"
echo
echo "=== bellman residual (3M samples) ==="
$KB bellman --table "$T" --samples 3000000
echo
echo "=== selfplay: optimal vs optimal (5M games, consistency vs V(empty)) ==="
$KB selfplay --table "$T" --games 5000000 --p1 optimal --p2 optimal --seed 42
echo
echo "=== selfplay: optimal vs greedy / greedy vs optimal (1M each) ==="
$KB selfplay --table "$T" --games 1000000 --p1 optimal --p2 greedy --seed 43
$KB selfplay --table "$T" --games 1000000 --p1 greedy --p2 optimal --seed 44
echo
echo "=== selfplay: optimal vs random / random vs optimal (1M each) ==="
$KB selfplay --table "$T" --games 1000000 --p1 optimal --p2 random --seed 45
$KB selfplay --table "$T" --games 1000000 --p1 random --p2 optimal --seed 46
echo
echo "=== selfplay: greedy vs greedy baseline (1M) ==="
$KB selfplay --table "$T" --games 1000000 --p1 greedy --p2 greedy --seed 47
echo
echo "=== sample position queries ==="
$KB best --table "$T" 65/2/- -/33/1 5
echo
$KB best --table "$T" 44/-/12 6/44/- 4
