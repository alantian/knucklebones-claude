//! Interactive analysis console for the solved game.
//!
//! Loads the 19.25 GB value table once, then answers position queries:
//! the user types the current position (and optionally their roll) and
//! gets every legal move's exact game value, best move highlighted.

use crate::game::{Tables, NV};
use crate::notation::parse_state;
use crate::solver::{action_value, state_sums, state_value, Ranker, Value};
use std::io::{BufRead, Write};

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const GREEN: &str = "\x1b[32m";
const CYAN: &str = "\x1b[36m";
const YELLOW: &str = "\x1b[33m";

const COL_NAMES: [&str; 3] = ["left", "middle", "right"];

pub fn run(t: &Tables, rk: &Ranker, v: &Value) {
    println!();
    println!("{BOLD}  Knucklebones — exact optimal play{RESET}");
    println!("{DIM}  every value is P(win) + ½·P(draw) under perfect play by both sides{RESET}");
    println!();
    help();
    let stdin = std::io::stdin();
    loop {
        print!("{BOLD}kb>{RESET} ");
        std::io::stdout().flush().unwrap();
        let mut line = String::new();
        if stdin.lock().read_line(&mut line).unwrap_or(0) == 0 {
            break; // EOF
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            [] => continue,
            ["quit" | "exit" | "q"] => break,
            ["help" | "h" | "?"] => help(),
            [mover, opp] => query(t, rk, v, mover, opp, None),
            [mover, opp, roll] => match roll.parse::<usize>() {
                Ok(r) if (1..=6).contains(&r) => query(t, rk, v, mover, opp, Some(r - 1)),
                _ => println!("  {YELLOW}roll must be 1..6{RESET}"),
            },
            _ => println!("  {YELLOW}too many words — type 'help'{RESET}"),
        }
    }
    println!("bye");
}

fn help() {
    println!("  enter:  {BOLD}<your-board> <opponent-board> [roll]{RESET}");
    println!("  boards: three /-separated columns, dice as digits, '-' = empty column");
    println!();
    println!("    example:  {CYAN}65/2/- -/33/1 5{RESET}     you have 6+5 left, 2 middle;");
    println!("              opponent has 3+3 middle, 1 right; you rolled a 5");
    println!();
    println!("  omit the roll to see the analysis for every possible roll.");
    println!("  'help' shows this text, 'quit' exits.");
    println!();
}

fn query(t: &Tables, rk: &Ranker, v: &Value, mover: &str, opp: &str, roll: Option<usize>) {
    let p = match parse_state(t, mover, opp) {
        Ok(p) => p,
        Err(e) => {
            println!("  {YELLOW}{e}{RESET}");
            return;
        }
    };
    let (msum, osum, mtot, otot) = state_sums(t, &p);
    draw_boards(t, &p, mtot, otot);
    if msum >= 9 || osum >= 9 {
        println!(
            "  the game is over (a board is full): {}",
            verdict(mtot, otot)
        );
        return;
    }
    match roll {
        Some(d) => show_moves(t, rk, v, &p, msum, mtot, otot, d),
        None => show_all_rolls(t, rk, v, &p, msum, mtot, otot),
    }
    println!();
}

fn verdict(ms: i32, os: i32) -> String {
    if ms > os {
        format!("{ms} - {os}, mover wins")
    } else if ms == os {
        format!("{ms} - {os}, tie")
    } else {
        format!("{ms} - {os}, opponent wins")
    }
}

/// Both boards side by side, stacks growing upward, column scores below.
fn draw_boards(t: &Tables, p: &[u32; 3], mtot: i32, otot: i32) {
    let m: Vec<u16> = p.iter().map(|&x| t.pair_ab[x as usize].0).collect();
    let o: Vec<u16> = p.iter().map(|&x| t.pair_ab[x as usize].1).collect();
    let cell = |id: u16, row: usize| -> String {
        match t.col_dice[id as usize].get(row) {
            Some(d) => format!(" {d} "),
            None => format!(" {DIM}·{RESET} "),
        }
    };
    println!();
    println!("     {BOLD}YOU{RESET} (to move, {mtot} pts)      {BOLD}OPPONENT{RESET} ({otot} pts)");
    println!("    ┌───┬───┬───┐         ┌───┬───┬───┐");
    for row in (0..3).rev() {
        println!(
            "    │{}│{}│{}│         │{}│{}│{}│",
            cell(m[0], row),
            cell(m[1], row),
            cell(m[2], row),
            cell(o[0], row),
            cell(o[1], row),
            cell(o[2], row),
        );
    }
    println!("    └───┴───┴───┘         └───┴───┴───┘");
    let sc = |id: u16| t.col_score[id as usize];
    println!(
        "    {DIM} {:>2}  {:>2}  {:>2}               {:>2}  {:>2}  {:>2} {RESET}",
        sc(m[0]),
        sc(m[1]),
        sc(m[2]),
        sc(o[0]),
        sc(o[1]),
        sc(o[2]),
    );
    println!();
}

fn bar(val: f32) -> String {
    let width = 24usize;
    let filled = (val.clamp(0.0, 1.0) * width as f32).round() as usize;
    format!("{}{}", "█".repeat(filled), "░".repeat(width - filled))
}

fn show_moves(
    t: &Tables,
    rk: &Ranker,
    v: &Value,
    p: &[u32; 3],
    msum: u32,
    mtot: i32,
    otot: i32,
    d: usize,
) {
    let vals: Vec<Option<f32>> = (0..3)
        .map(|i| action_value(t, rk, v, 3, p, msum, mtot, otot, d, i))
        .collect();
    let best = vals
        .iter()
        .flatten()
        .cloned()
        .fold(f32::NEG_INFINITY, f32::max);
    println!("  you rolled a {BOLD}{}{RESET}:", d + 1);
    for i in 0..3 {
        match vals[i] {
            Some(val) => {
                let is_best = val >= best - 1e-9;
                let (mark, color) = if is_best { ("►", GREEN) } else { (" ", "") };
                println!(
                    "   {color}{mark} column {} ({:<6})  {val:.4}  {}{}{RESET}",
                    i + 1,
                    COL_NAMES[i],
                    bar(val),
                    if is_best { "  ← best" } else { "" },
                );
            }
            None => println!(
                "   {DIM}  column {} ({:<6})  full{RESET}",
                i + 1,
                COL_NAMES[i]
            ),
        }
    }
}

fn show_all_rolls(
    t: &Tables,
    rk: &Ranker,
    v: &Value,
    p: &[u32; 3],
    msum: u32,
    mtot: i32,
    otot: i32,
) {
    let sv = state_value(t, rk, v, 3, p, msum, mtot, otot);
    println!(
        "  state value before rolling: {BOLD}{sv:.4}{RESET}  {}",
        bar(sv)
    );
    println!("  best move for each possible roll:");
    for d in 0..NV {
        let mut best = f32::NEG_INFINITY;
        let mut arg = 0;
        for i in 0..3 {
            if let Some(val) = action_value(t, rk, v, 3, p, msum, mtot, otot, d, i) {
                if val > best {
                    best = val;
                    arg = i;
                }
            }
        }
        println!(
            "    roll {}: {GREEN}column {} ({:<6}){RESET}  value {best:.4}",
            d + 1,
            arg + 1,
            COL_NAMES[arg],
        );
    }
}
