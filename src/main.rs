//! `kb` — exact solver and optimal-play tools for Knucklebones.
//!
//! Subcommands:
//!   solve      run value iteration and write the value table
//!   tui        interactive analysis console (loads the table once)
//!   best       one-shot query: best move for a position and roll
//!   shell      plain-text query REPL (machine-friendly `tui`)
//!   value      game value of the empty board + first-move values
//!   analyze    opening theory tables
//!   selfplay   simulate games between optimal/greedy/random policies
//!   bellman    fixed-point residual check on sampled states
//!   export-n1  dump the 1-column table as CSV for the Python validator

mod game;
mod notation;
mod solver;
mod tui;

use game::{Tables, NV};
use notation::parse_state;
use solver::{action_value, state_sums, state_value, Ranker, Value};
use std::collections::HashMap;
use std::io::BufRead;
use std::time::Instant;

// ---------------------------------------------------------------- policies

#[derive(Clone, Copy, PartialEq)]
enum Policy {
    Optimal,
    Greedy,
    Random,
}

impl Policy {
    fn parse(s: &str) -> Policy {
        match s {
            "optimal" => Policy::Optimal,
            "greedy" => Policy::Greedy,
            "random" => Policy::Random,
            _ => panic!("unknown policy '{s}' (optimal|greedy|random)"),
        }
    }
}

/// splitmix64 — small, fast, high-quality PRNG for simulations.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        ((self.next() as u128 * n as u128) >> 64) as u64
    }
}

fn choose_action(
    t: &Tables,
    rk: &Ranker,
    v: Option<&Value>,
    ncols: usize,
    p: &[u32],
    msum: u32,
    mtot: i32,
    otot: i32,
    d: usize,
    pol: Policy,
    rng: &mut Rng,
) -> usize {
    match pol {
        Policy::Optimal => {
            let v = v.expect("optimal policy needs a table");
            let mut best = -1f32;
            let mut arg = usize::MAX;
            for i in 0..ncols {
                if let Some(val) = action_value(t, rk, v, ncols, p, msum, mtot, otot, d, i) {
                    if val > best {
                        best = val;
                        arg = i;
                    }
                }
            }
            arg
        }
        Policy::Greedy => {
            // maximize the immediate score swing (own gain + destroyed points)
            let mut best = i32::MIN;
            let mut arg = usize::MAX;
            for i in 0..ncols {
                let q = t.place[p[i] as usize][d];
                if q < 0 {
                    continue;
                }
                let q = q as usize;
                let gain = (t.mscore[q] as i32 - t.mscore[p[i] as usize] as i32)
                    + (t.oscore[p[i] as usize] as i32 - t.oscore[q] as i32);
                if gain > best {
                    best = gain;
                    arg = i;
                }
            }
            arg
        }
        Policy::Random => {
            let legal: Vec<usize> = (0..ncols)
                .filter(|&i| t.place[p[i] as usize][d] >= 0)
                .collect();
            legal[rng.below(legal.len() as u64) as usize]
        }
    }
}

/// Play one game; returns (outcome for the first mover: 1 / 0.5 / 0, plies).
fn play_game(
    t: &Tables,
    rk: &Ranker,
    v: Option<&Value>,
    ncols: usize,
    pol1: Policy,
    pol2: Policy,
    rng: &mut Rng,
) -> (f64, u32) {
    let mut p = vec![t.empty_pair(); ncols];
    let mut first_moves = true;
    let mut plies = 0u32;
    loop {
        let (msum, _osum, mtot, otot) = state_sums(t, &p);
        let d = rng.below(6) as usize;
        let pol = if first_moves { pol1 } else { pol2 };
        let i = choose_action(t, rk, v, ncols, &p, msum, mtot, otot, d, pol, rng);
        let q = t.place[p[i] as usize][d];
        debug_assert!(q >= 0);
        let q = q as u32;
        plies += 1;
        if msum == 3 * ncols as u32 - 1 {
            // this placement fills the mover's board: game over
            let ms = mtot - t.mscore[p[i] as usize] as i32 + t.mscore[q as usize] as i32;
            let os = otot - t.oscore[p[i] as usize] as i32 + t.oscore[q as usize] as i32;
            let mover = if ms > os {
                1.0
            } else if ms == os {
                0.5
            } else {
                0.0
            };
            return (if first_moves { mover } else { 1.0 - mover }, plies);
        }
        p[i] = q;
        for x in p.iter_mut() {
            *x = t.flip[*x as usize]; // swap perspectives: opponent moves next
        }
        first_moves = !first_moves;
    }
}

// ---------------------------------------------------------------- commands

struct Args {
    flags: HashMap<String, String>,
    pos: Vec<String>,
}

impl Args {
    fn get<T: std::str::FromStr>(&self, key: &str, default: T) -> T
    where
        T::Err: std::fmt::Debug,
    {
        self.flags
            .get(key)
            .map(|s| s.parse().unwrap_or_else(|e| panic!("bad --{key}: {e:?}")))
            .unwrap_or(default)
    }
    fn require(&self, key: &str) -> &str {
        self.flags
            .get(key)
            .unwrap_or_else(|| panic!("--{key} is required"))
    }
    fn ncols(&self) -> usize {
        let n: usize = self.get("cols", 3);
        assert!((1..=3).contains(&n), "--cols must be 1..=3");
        n
    }
}

fn load_for(args: &Args, rk: &Ranker) -> (usize, Value) {
    let ncols = args.ncols();
    let path = args.require("table");
    let n = rk.n_states(ncols);
    eprintln!("loading {path} ({:.2} GB) ...", n as f64 * 4.0 / 1e9);
    let t0 = Instant::now();
    let v = Value::load(path, n);
    eprintln!("loaded in {:.1}s", t0.elapsed().as_secs_f64());
    (ncols, v)
}

fn cmd_solve(t: &Tables, rk: &Ranker, args: &Args) {
    let ncols = args.ncols();
    let out = args.require("out").to_string();
    let tol: f32 = args.get("tol", 1e-6);
    let max_sweeps: usize = args.get("max-sweeps", 1000);
    let default_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(8);
    let threads: usize = args.get("threads", default_threads);
    let init: f32 = args.get("init", 0.5);
    let checkpoint_mins: f64 = args.get("checkpoint-mins", 20.0);

    let n = rk.n_states(ncols);
    println!(
        "solving ncols={ncols}: {n} states ({:.2} GB), threads={threads}, tol={tol:e}, init={init}",
        n as f64 * 4.0 / 1e9
    );
    let t_alloc = Instant::now();
    let v = if let Some(resume) = args.flags.get("resume") {
        println!("resuming from {resume}");
        Value::load(resume, n)
    } else {
        Value::new(n as usize, init)
    };
    println!("table ready in {:.1}s", t_alloc.elapsed().as_secs_f64());

    let root = rk.rank(ncols, &vec![t.empty_pair(); ncols]);
    let t0 = Instant::now();
    let mut last_ckpt = Instant::now();
    for sweep_i in 0..max_sweeps {
        let fwd = sweep_i % 2 == 0;
        let s0 = Instant::now();
        let delta = solver::sweep(t, rk, &v, ncols, threads, fwd);
        println!(
            "sweep {:3} dir={} delta={:.3e} V(empty)={:.7} sweep_s={:.1} total_s={:.0}",
            sweep_i + 1,
            if fwd { "fwd" } else { "rev" },
            delta,
            v.get(root),
            s0.elapsed().as_secs_f64(),
            t0.elapsed().as_secs_f64()
        );
        let done = delta < tol;
        if done || last_ckpt.elapsed().as_secs_f64() > checkpoint_mins * 60.0 {
            let meta = format!(
                "{{\"ncols\":{ncols},\"n_states\":{n},\"sweeps\":{},\"last_delta\":{delta:e},\
                 \"tol\":{tol:e},\"converged\":{done},\"v_empty\":{:.7},\"elapsed_s\":{:.0}}}",
                sweep_i + 1,
                v.get(root),
                t0.elapsed().as_secs_f64()
            );
            let c0 = Instant::now();
            v.save(&out);
            std::fs::write(format!("{out}.meta.json"), meta).expect("write meta");
            last_ckpt = Instant::now();
            println!(
                "checkpoint -> {out} ({:.0}s){}",
                c0.elapsed().as_secs_f64(),
                if done { " [CONVERGED]" } else { "" }
            );
        }
        if done {
            println!(
                "converged after {} sweeps; V(empty) = {:.7}",
                sweep_i + 1,
                v.get(root)
            );
            return;
        }
    }
    println!("NOT converged after {max_sweeps} sweeps");
}

fn print_best(t: &Tables, rk: &Ranker, v: &Value, p: &[u32], d: usize) {
    let (msum, osum, mtot, otot) = state_sums(t, p);
    if msum >= 9 || osum >= 9 {
        println!("state is terminal (a board is full)");
        return;
    }
    let names = ["left", "middle", "right"];
    let mut best = -1f32;
    let mut arg = None;
    for i in 0..3 {
        match action_value(t, rk, v, 3, p, msum, mtot, otot, d, i) {
            Some(val) => {
                println!("  column {} ({}): value {:.6}", i + 1, names[i], val);
                if val > best {
                    best = val;
                    arg = Some(i);
                }
            }
            None => println!("  column {} ({}): full", i + 1, names[i]),
        }
    }
    if let Some(i) = arg {
        println!(
            "best: column {} ({})  [state value before roll: {:.6}]",
            i + 1,
            names[i],
            state_value(t, rk, v, 3, p, msum, mtot, otot)
        );
    }
}

fn cmd_best(t: &Tables, rk: &Ranker, args: &Args) {
    let (ncols, v) = load_for(args, rk);
    assert_eq!(ncols, 3, "best/shell/tui support the full 3-column game");
    let [mover, opp, roll] = &args.pos[..] else {
        panic!("usage: kb best --table T <mover-board> <opp-board> <roll>");
    };
    let p = parse_state(t, mover, opp).unwrap_or_else(|e| panic!("{e}"));
    let d = roll.parse::<usize>().expect("roll 1..=6") - 1;
    assert!(d < NV);
    println!("mover: {mover}  opponent: {opp}  roll: {}", d + 1);
    print_best(t, rk, &v, &p, d);
}

fn cmd_shell(t: &Tables, rk: &Ranker, args: &Args) {
    let (ncols, v) = load_for(args, rk);
    assert_eq!(ncols, 3);
    println!("ready # input: <mover-board> <opp-board> <roll> ; e.g. 65/2/- -/33/1 5");
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            [] => continue,
            ["quit"] => break,
            [mover, opp, roll] => match (parse_state(t, mover, opp), roll.parse::<usize>()) {
                (Ok(p), Ok(r)) if (1..=6).contains(&r) => print_best(t, rk, &v, &p, r - 1),
                (Err(e), _) => println!("error: {e}"),
                _ => println!("error: bad roll"),
            },
            _ => println!("error: need <mover-board> <opp-board> <roll>"),
        }
        println!();
    }
}

fn cmd_tui(t: &Tables, rk: &Ranker, args: &Args) {
    let (ncols, v) = load_for(args, rk);
    assert_eq!(ncols, 3, "the TUI supports the full 3-column game");
    tui::run(t, rk, &v);
}

fn cmd_value(t: &Tables, rk: &Ranker, args: &Args) {
    let (ncols, v) = load_for(args, rk);
    let p = vec![t.empty_pair(); ncols];
    println!("V(empty, to-move) = {:.7}", v.get(rk.rank(ncols, &p)));
    let (msum, _osum, mtot, otot) = state_sums(t, &p);
    println!("first-move action values by roll (all columns equivalent at empty board):");
    for d in 0..NV {
        let val = action_value(t, rk, &v, ncols, &p, msum, mtot, otot, d, 0).unwrap();
        println!("  roll {}: {:.6}", d + 1, val);
    }
}

fn cmd_analyze(t: &Tables, rk: &Ranker, args: &Args) {
    let (ncols, v) = load_for(args, rk);
    assert_eq!(ncols, 3);
    let e = t.empty_pair();
    let p = vec![e; ncols];
    println!("=== Knucklebones exact solution ===");
    println!(
        "V(empty board, player to move) = {:.7}",
        v.get(rk.rank(ncols, &p))
    );
    println!("(win prob with draws counted half, both sides optimal)");
    println!();
    println!("First move (all columns equivalent on an empty board):");
    let (msum, _osum, mtot, otot) = state_sums(t, &p);
    for d in 0..NV {
        let val = action_value(t, rk, &v, ncols, &p, msum, mtot, otot, d, 0).unwrap();
        println!(
            "  roll {}: place anywhere, value for mover {:.6}",
            d + 1,
            val
        );
    }
    println!();
    println!("Second move: P1 placed r1 (column 1); P2 rolls r2 and can place");
    println!("facing P1's die (col 1) or in an empty column (col 2/3):");
    println!("  r1\\r2 |  1     2     3     4     5     6");
    for r1 in 0..NV {
        let empty_col = t.col_id_of[&Vec::new()];
        let with_r1 = t.col_id_of[&vec![(r1 + 1) as u8]];
        let pp = [t.pair_id_of[&(empty_col, with_r1)], e, e];
        let (ms, _os, mt, ot) = state_sums(t, &pp);
        let mut row = format!("   {}   |", r1 + 1);
        for r2 in 0..NV {
            let facing = action_value(t, rk, &v, 3, &pp, ms, mt, ot, r2, 0).unwrap();
            let fresh = action_value(t, rk, &v, 3, &pp, ms, mt, ot, r2, 1).unwrap();
            row.push_str(if facing > fresh + 1e-6 {
                "  F  "
            } else if fresh > facing + 1e-6 {
                "  E  "
            } else {
                "  =  "
            });
        }
        println!("{row}");
    }
    println!("  (F = place facing P1's die, E = place in an empty column, = equal)");
}

fn cmd_selfplay(t: &Tables, rk: &Ranker, args: &Args) {
    let ncols = args.ncols();
    let pol1 = Policy::parse(
        args.flags
            .get("p1")
            .map(String::as_str)
            .unwrap_or("optimal"),
    );
    let pol2 = Policy::parse(
        args.flags
            .get("p2")
            .map(String::as_str)
            .unwrap_or("optimal"),
    );
    let games: u64 = args.get("games", 100_000);
    let seed: u64 = args.get("seed", 12345);
    let v = if pol1 == Policy::Optimal || pol2 == Policy::Optimal {
        Some(Value::load(args.require("table"), rk.n_states(ncols)))
    } else {
        None
    };
    let mut rng = Rng(seed);
    let (mut w, mut dr, mut l) = (0u64, 0u64, 0u64);
    let mut plies_tot = 0u64;
    let t0 = Instant::now();
    for _ in 0..games {
        let (o, plies) = play_game(t, rk, v.as_ref(), ncols, pol1, pol2, &mut rng);
        plies_tot += plies as u64;
        match o {
            x if x > 0.75 => w += 1,
            x if x > 0.25 => dr += 1,
            _ => l += 1,
        }
    }
    let mean = (w as f64 + 0.5 * dr as f64) / games as f64;
    println!(
        "p1={} p2={} games={games}: p1 W {w} / D {dr} / L {l}  mean outcome {mean:.5} \
         (se {:.5})  avg plies {:.2}  [{:.1}s]",
        args.flags
            .get("p1")
            .map(String::as_str)
            .unwrap_or("optimal"),
        args.flags
            .get("p2")
            .map(String::as_str)
            .unwrap_or("optimal"),
        (0.25f64 / games as f64).sqrt(), // outcome variance is at most 1/4
        plies_tot as f64 / games as f64,
        t0.elapsed().as_secs_f64()
    );
}

fn cmd_bellman(t: &Tables, rk: &Ranker, args: &Args) {
    let (ncols, v) = load_for(args, rk);
    let samples: u64 = args.get("samples", 1_000_000);
    let seed: u64 = args.get("seed", 999);
    let n = rk.n_states(ncols);
    let mut rng = Rng(seed);
    let (mut maxr, mut sum, mut cnt) = (0f64, 0f64, 0u64);
    while cnt < samples {
        let r = rng.below(n);
        let p = rk.unrank(ncols, r);
        let (msum, osum, mtot, otot) = state_sums(t, &p);
        if msum >= 3 * ncols as u32 || osum >= 3 * ncols as u32 {
            continue; // terminal or unreachable: not part of the fixed point
        }
        let val = state_value(t, rk, &v, ncols, &p, msum, mtot, otot);
        let res = (val as f64 - v.get(r) as f64).abs();
        maxr = maxr.max(res);
        sum += res;
        cnt += 1;
    }
    println!(
        "bellman residual over {cnt} sampled states: max {maxr:.3e}, mean {:.3e}",
        sum / cnt as f64
    );
}

fn cmd_export_n1(t: &Tables, rk: &Ranker, args: &Args) {
    let v = Value::load(args.require("table"), rk.n_states(1));
    let out = args.require("out");
    let mut s = String::new();
    for p in 0..game::N_PAIRS {
        let (a, b) = t.pair_ab[p];
        s.push_str(&format!(
            "{};{};{:.7}\n",
            t.col_string(a),
            t.col_string(b),
            v.get(p as u64)
        ));
    }
    std::fs::write(out, s).expect("write csv");
    println!("wrote {out}");
}

const USAGE: &str = "usage: kb <command> [--flag value ...] [positional...]

  solve     --cols N --out PATH [--tol 1e-6] [--threads N] [--resume PATH]
  tui       --table PATH                     interactive analysis console
  best      --table PATH <mover> <opp> <roll>
  shell     --table PATH                     plain query REPL
  value     --table PATH [--cols N]
  analyze   --table PATH
  selfplay  --table PATH [--games N] [--p1 optimal|greedy|random] [--p2 ...]
  bellman   --table PATH [--samples N]
  export-n1 --table PATH --out CSV           (1-column table only)

boards: 3 columns separated by '/', dice as digits, '-' = empty; e.g. 65/2/-";

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let mut args = Args {
        flags: HashMap::new(),
        pos: vec![],
    };
    let mut i = 1;
    while i < argv.len() {
        if let Some(k) = argv[i].strip_prefix("--") {
            args.flags
                .insert(k.to_string(), argv.get(i + 1).cloned().unwrap_or_default());
            i += 2;
        } else {
            args.pos.push(argv[i].clone());
            i += 1;
        }
    }

    let t = Tables::new();
    let rk = Ranker::new();
    match argv[0].as_str() {
        "solve" => cmd_solve(&t, &rk, &args),
        "tui" => cmd_tui(&t, &rk, &args),
        "best" => cmd_best(&t, &rk, &args),
        "shell" => cmd_shell(&t, &rk, &args),
        "value" => cmd_value(&t, &rk, &args),
        "analyze" => cmd_analyze(&t, &rk, &args),
        "selfplay" => cmd_selfplay(&t, &rk, &args),
        "bellman" => cmd_bellman(&t, &rk, &args),
        "export-n1" => cmd_export_n1(&t, &rk, &args),
        other => {
            eprintln!("unknown command '{other}'\n{USAGE}");
            std::process::exit(2);
        }
    }
}
