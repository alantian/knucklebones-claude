//! Exact solver: parallel in-place value iteration over mover-perspective
//! states.
//!
//! A state is an unordered multiset {p1,p2,p3} of column-pair ids (the game
//! is invariant under permuting column indices, applied to both boards at
//! once). Ranked in the combinatorial number system (colex):
//!   rank(p1<=p2<=p3) = C(p3+2,3) + C(p2+1,2) + C(p1,1)
//! U(s) = value for the player about to roll: P(win) + 0.5*P(draw) under
//! optimal play by both. Successor after a placement swaps roles, so
//! child value enters as 1 - U(child).

use crate::game::{Tables, NV, N_PAIRS};
use std::sync::atomic::{AtomicU32, Ordering};

/// Shared value table; f32 bits behind relaxed atomics so parallel
/// asynchronous Gauss-Seidel sweeps are race-free.
pub struct Value {
    ptr: *mut u32,
    pub len: usize,
    _own: Vec<u32>,
}
unsafe impl Sync for Value {}
unsafe impl Send for Value {}

impl Value {
    pub fn new(len: usize, init: f32) -> Value {
        let mut own = vec![init.to_bits(); len];
        let ptr = own.as_mut_ptr();
        Value {
            ptr,
            len,
            _own: own,
        }
    }
    #[inline(always)]
    pub fn get(&self, i: u64) -> f32 {
        let a = unsafe { &*(self.ptr.add(i as usize) as *const AtomicU32) };
        f32::from_bits(a.load(Ordering::Relaxed))
    }
    #[inline(always)]
    pub fn set(&self, i: u64, x: f32) {
        let a = unsafe { &*(self.ptr.add(i as usize) as *const AtomicU32) };
        a.store(x.to_bits(), Ordering::Relaxed);
    }
    pub fn as_bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr as *const u8, self.len * 4) }
    }
    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr as *mut u8, self.len * 4) }
    }

    /// Atomically persist the table (write to a temp file, then rename).
    pub fn save(&self, path: &str) {
        use std::io::Write;
        let tmp = format!("{path}.tmp");
        let mut f = std::fs::File::create(&tmp).expect("create table file");
        f.write_all(self.as_bytes()).expect("write table");
        drop(f);
        std::fs::rename(&tmp, path).expect("rename table");
    }

    /// Load a table, verifying it has exactly `expect_len` f32 entries.
    pub fn load(path: &str, expect_len: u64) -> Value {
        use std::io::Read;
        let mut f = std::fs::File::open(path).unwrap_or_else(|e| panic!("open {path}: {e}"));
        let flen = f.metadata().expect("stat").len();
        assert_eq!(
            flen,
            expect_len * 4,
            "table size mismatch: {path} has {flen} bytes, expected {} \
             (wrong --cols for this table?)",
            expect_len * 4
        );
        let mut v = Value::new(expect_len as usize, 0.0);
        f.read_exact(v.as_bytes_mut()).expect("read table");
        v
    }
}

/// rank helper tables: c1[p]=C(p,1), c2[p]=C(p+1,2), c3[p]=C(p+2,3)
pub struct Ranker {
    pub c2: Vec<u64>,
    pub c3: Vec<u64>,
}

impl Ranker {
    pub fn new() -> Ranker {
        let p = N_PAIRS as u64;
        let c2 = (0..=p).map(|x| x * (x + 1) / 2).collect();
        let c3 = (0..=p).map(|x| x * (x + 1) * (x + 2) / 6).collect();
        Ranker { c2, c3 }
    }
    pub fn n_states(&self, ncols: usize) -> u64 {
        let p = N_PAIRS as u64;
        match ncols {
            1 => p,
            2 => p * (p + 1) / 2,
            3 => p * (p + 1) * (p + 2) / 6,
            _ => panic!("ncols must be 1..=3"),
        }
    }
    #[inline(always)]
    pub fn rank(&self, ncols: usize, s: &[u32]) -> u64 {
        match ncols {
            1 => s[0] as u64,
            2 => {
                let (a, b) = if s[0] <= s[1] {
                    (s[0], s[1])
                } else {
                    (s[1], s[0])
                };
                self.c2[b as usize] + a as u64
            }
            3 => {
                let (mut a, mut b, mut c) = (s[0], s[1], s[2]);
                if a > b {
                    std::mem::swap(&mut a, &mut b);
                }
                if b > c {
                    std::mem::swap(&mut b, &mut c);
                }
                if a > b {
                    std::mem::swap(&mut a, &mut b);
                }
                self.c3[c as usize] + self.c2[b as usize] + a as u64
            }
            _ => unreachable!(),
        }
    }
    /// inverse of rank (used for sampled Bellman-residual checks)
    pub fn unrank(&self, ncols: usize, mut r: u64) -> Vec<u32> {
        let mut out = vec![0u32; ncols];
        if ncols == 3 {
            let mut p = match self.c3.binary_search(&r) {
                Ok(i) => i,
                Err(i) => i - 1,
            };
            // binary_search on non-strictly-increasing start (c3[0]=c3[1]=0):
            // take the largest p with c3[p] <= r
            while p + 1 < self.c3.len() && self.c3[p + 1] <= r {
                p += 1;
            }
            out[2] = p as u32;
            r -= self.c3[p];
        }
        if ncols >= 2 {
            let mut p = match self.c2.binary_search(&r) {
                Ok(i) => i,
                Err(i) => i - 1,
            };
            while p + 1 < self.c2.len() && self.c2[p + 1] <= r {
                p += 1;
            }
            let cap = if ncols == 3 {
                out[2] as usize
            } else {
                usize::MAX
            };
            if p > cap {
                p = cap;
            }
            out[1] = p as u32;
            r -= self.c2[p];
        }
        out[0] = r as u32;
        out
    }
}

/// Value of taking action `i` (place die `d` 0-based into column-pair slot
/// `i`) from mover-perspective state `p` (any order). Returns None if the
/// mover column is full. `msum`/`mtot`/`otot`: mover dice count and both
/// score totals of `p`.
#[inline(always)]
pub fn action_value(
    t: &Tables,
    rk: &Ranker,
    v: &Value,
    ncols: usize,
    p: &[u32],
    msum: u32,
    mtot: i32,
    otot: i32,
    d: usize,
    i: usize,
) -> Option<f32> {
    let q = t.place[p[i] as usize][d];
    if q < 0 {
        return None;
    }
    let q = q as usize;
    if msum == 3 * ncols as u32 - 1 {
        // this placement fills the mover's board: terminal
        let ms = mtot - t.mscore[p[i] as usize] as i32 + t.mscore[q] as i32;
        let os = otot - t.oscore[p[i] as usize] as i32 + t.oscore[q] as i32;
        return Some(if ms > os {
            1.0
        } else if ms == os {
            0.5
        } else {
            0.0
        });
    }
    let mut s = [0u32; 3];
    for j in 0..ncols {
        s[j] = t.flip[p[j] as usize] as u32;
    }
    s[i] = t.flip[q] as u32;
    let r = rk.rank(ncols, &s[..ncols]);
    Some(1.0 - v.get(r))
}

/// Full Bellman update for a sorted state (used by sweeps and residual
/// checks). Requires msum < 3*ncols and osum < 3*ncols.
#[inline(always)]
pub fn state_value(
    t: &Tables,
    rk: &Ranker,
    v: &Value,
    ncols: usize,
    p: &[u32],
    msum: u32,
    mtot: i32,
    otot: i32,
) -> f32 {
    let mut total = 0f64;
    for d in 0..NV {
        let mut best = -1f32;
        for i in 0..ncols {
            if i > 0 && p[i] == p[i - 1] {
                continue; // identical column-pair: same successor
            }
            if let Some(val) = action_value(t, rk, v, ncols, p, msum, mtot, otot, d, i) {
                if val > best {
                    best = val;
                }
            }
        }
        total += best as f64;
    }
    (total / 6.0) as f32
}

/// (mover dice count, opponent dice count, mover score, opponent score)
pub fn state_sums(t: &Tables, p: &[u32]) -> (u32, u32, i32, i32) {
    let mut msum = 0;
    let mut osum = 0;
    let mut mtot = 0;
    let mut otot = 0;
    for &x in p {
        msum += t.msize[x as usize] as u32;
        osum += t.osize[x as usize] as u32;
        mtot += t.mscore[x as usize] as i32;
        otot += t.oscore[x as usize] as i32;
    }
    (msum, osum, mtot, otot)
}

/// One parallel Gauss-Seidel sweep; returns max |delta|.
/// `fwd` alternates the outer iteration direction between sweeps.
pub fn sweep(t: &Tables, rk: &Ranker, v: &Value, ncols: usize, threads: usize, fwd: bool) -> f32 {
    match ncols {
        1 => sweep1(t, rk, v, fwd),
        2 => sweep_n(t, rk, v, 2, threads, fwd),
        3 => sweep_n(t, rk, v, 3, threads, fwd),
        _ => panic!(),
    }
}

fn sweep1(t: &Tables, rk: &Ranker, v: &Value, fwd: bool) -> f32 {
    let mut maxd = 0f32;
    let n = N_PAIRS;
    for k in 0..n {
        let p1 = if fwd { k } else { n - 1 - k } as u32;
        let p = [p1];
        let (msum, osum, mtot, otot) = state_sums(t, &p);
        if msum >= 3 || osum >= 3 {
            continue;
        }
        let val = state_value(t, rk, v, 1, &p, msum, mtot, otot);
        let r = p1 as u64;
        let d = (val - v.get(r)).abs();
        if d > maxd {
            maxd = d;
        }
        v.set(r, val);
    }
    maxd
}

/// Balanced partition of the outer coordinate range by state count.
fn chunks(ncols: usize, threads: usize) -> Vec<(usize, usize)> {
    let n = N_PAIRS;
    let weight = |p: usize| -> u64 {
        match ncols {
            2 => (p + 1) as u64,
            3 => ((p + 1) * (p + 2) / 2) as u64,
            _ => 1,
        }
    };
    let total: u64 = (0..n).map(weight).sum();
    let per = total / threads as u64 + 1;
    let mut out = vec![];
    let mut start = 0usize;
    let mut acc = 0u64;
    for p in 0..n {
        acc += weight(p);
        if acc >= per {
            out.push((start, p + 1));
            start = p + 1;
            acc = 0;
        }
    }
    if start < n {
        out.push((start, n));
    }
    out
}

fn sweep_n(t: &Tables, rk: &Ranker, v: &Value, ncols: usize, threads: usize, fwd: bool) -> f32 {
    let parts = chunks(ncols, threads);
    std::thread::scope(|s| {
        let handles: Vec<_> = parts
            .iter()
            .map(|&(lo, hi)| {
                s.spawn(move || {
                    if ncols == 2 {
                        sweep2_chunk(t, rk, v, lo, hi, fwd)
                    } else {
                        sweep3_chunk(t, rk, v, lo, hi, fwd)
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .fold(0f32, f32::max)
    })
}

fn sweep2_chunk(t: &Tables, rk: &Ranker, v: &Value, lo: usize, hi: usize, fwd: bool) -> f32 {
    let mut maxd = 0f32;
    let mut body = |p2: usize| {
        let ms2 = t.msize[p2] as u32;
        let os2 = t.osize[p2] as u32;
        let mt2 = t.mscore[p2] as i32;
        let ot2 = t.oscore[p2] as i32;
        let base = rk.c2[p2];
        for p1 in 0..=p2 {
            let msum = ms2 + t.msize[p1] as u32;
            if msum >= 6 {
                continue;
            }
            let osum = os2 + t.osize[p1] as u32;
            if osum >= 6 {
                continue;
            }
            let p = [p1 as u32, p2 as u32];
            let val = state_value(
                t,
                rk,
                v,
                2,
                &p,
                msum,
                mt2 + t.mscore[p1] as i32,
                ot2 + t.oscore[p1] as i32,
            );
            let r = base + p1 as u64;
            let d = (val - v.get(r)).abs();
            if d > maxd {
                maxd = d;
            }
            v.set(r, val);
        }
    };
    if fwd {
        for p2 in lo..hi {
            body(p2);
        }
    } else {
        for p2 in (lo..hi).rev() {
            body(p2);
        }
    }
    maxd
}

fn sweep3_chunk(t: &Tables, rk: &Ranker, v: &Value, lo: usize, hi: usize, fwd: bool) -> f32 {
    let mut maxd = 0f32;
    let mut body = |p3: usize| {
        let ms3 = t.msize[p3] as u32;
        let os3 = t.osize[p3] as u32;
        let mt3 = t.mscore[p3] as i32;
        let ot3 = t.oscore[p3] as i32;
        let base3 = rk.c3[p3];
        for p2 in 0..=p3 {
            let ms23 = ms3 + t.msize[p2] as u32;
            let os23 = os3 + t.osize[p2] as u32;
            if ms23 >= 9 && os23 >= 9 {
                continue;
            }
            let mt23 = mt3 + t.mscore[p2] as i32;
            let ot23 = ot3 + t.oscore[p2] as i32;
            let base23 = base3 + rk.c2[p2];
            for p1 in 0..=p2 {
                let msum = ms23 + t.msize[p1] as u32;
                if msum >= 9 {
                    continue;
                }
                let osum = os23 + t.osize[p1] as u32;
                if osum >= 9 {
                    continue;
                }
                let p = [p1 as u32, p2 as u32, p3 as u32];
                let val = state_value(
                    t,
                    rk,
                    v,
                    3,
                    &p,
                    msum,
                    mt23 + t.mscore[p1] as i32,
                    ot23 + t.oscore[p1] as i32,
                );
                let r = base23 + p1 as u64;
                let d = (val - v.get(r)).abs();
                if d > maxd {
                    maxd = d;
                }
                v.set(r, val);
            }
        }
    };
    if fwd {
        for p3 in lo..hi {
            body(p3);
        }
    } else {
        for p3 in (lo..hi).rev() {
            body(p3);
        }
    }
    maxd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_sequential_all_n() {
        let rk = Ranker::new();
        // For each N, enumeration order (colex) must produce sequential ranks
        // over a truncated pair universe.
        let cap = 25u32;
        for ncols in 1..=3usize {
            let mut expect = 0u64;
            match ncols {
                1 => {
                    for p1 in 0..cap {
                        assert_eq!(rk.rank(1, &[p1]), expect);
                        expect += 1;
                    }
                }
                2 => {
                    for p2 in 0..cap {
                        for p1 in 0..=p2 {
                            assert_eq!(rk.rank(2, &[p1, p2]), expect);
                            // order-invariance
                            assert_eq!(rk.rank(2, &[p2, p1]), expect);
                            expect += 1;
                        }
                    }
                }
                3 => {
                    for p3 in 0..cap {
                        for p2 in 0..=p3 {
                            for p1 in 0..=p2 {
                                assert_eq!(rk.rank(3, &[p1, p2, p3]), expect);
                                assert_eq!(rk.rank(3, &[p3, p1, p2]), expect);
                                assert_eq!(rk.rank(3, &[p2, p3, p1]), expect);
                                let un = rk.unrank(3, expect);
                                assert_eq!(un, vec![p1, p2, p3]);
                                expect += 1;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    #[test]
    fn n_states_matches_formula() {
        let rk = Ranker::new();
        assert_eq!(rk.n_states(1), 3067);
        assert_eq!(rk.n_states(2), 4_704_778);
        assert_eq!(rk.n_states(3), 4_812_987_894);
    }
}
