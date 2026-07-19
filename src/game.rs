//! Knucklebones game tables.
//!
//! Rules (verified against knucklebones.io's own engine code):
//! - Each player has 3 columns of up to 3 dice. On your turn you roll a d6
//!   (uniform 1..=6, visible before placing) and place it in one of your
//!   non-full columns.
//! - Placing value v in your column i removes ALL dice of value v from the
//!   opponent's column i.
//! - Column score: for each distinct value v with count c, add v*c*c.
//!   Total score = sum of the 3 columns.
//! - The game ends immediately when the placing player's board reaches 9
//!   dice. Higher total wins; equal totals is a tie.
//!
//! Key invariant: since placing v into column i wipes the other side's v's
//! in column i, the two columns facing each other never share a die value.
//! A "pair" below is (mover's column, opponent's column) at one column
//! index, restricted to disjoint supports: exactly 3067 such pairs.

use std::collections::HashMap;

pub const NV: usize = 6; // die faces 1..=6
pub const N_COLS: usize = 84; // multisets of size 0..=3 over 6 values
pub const N_PAIRS: usize = 3067; // ordered disjoint-support column pairs

pub fn score_column(c: &[u8]) -> u16 {
    let mut cnt = [0u16; 7];
    for &v in c {
        cnt[v as usize] += 1;
    }
    (1..=6u16)
        .map(|v| v * cnt[v as usize] * cnt[v as usize])
        .sum()
}

pub struct Tables {
    /// column id -> sorted dice values (ascending), size 0..=3
    pub col_dice: Vec<Vec<u8>>,
    pub col_score: Vec<u16>,
    pub col_id_of: HashMap<Vec<u8>, u16>,

    /// pair id -> (mover column id, opponent column id), disjoint supports
    pub pair_ab: Vec<(u16, u16)>,
    pub pair_id_of: HashMap<(u16, u16), u32>,
    /// pair with the two sides swapped
    pub flip: Vec<u32>,
    /// place[p][v-1]: pair after mover adds v (destroying opponent v's in
    /// this column); -1 if the mover column is already full
    pub place: Vec<[i32; NV]>,
    pub msize: Vec<u8>,
    pub osize: Vec<u8>,
    pub mscore: Vec<u16>,
    pub oscore: Vec<u16>,
}

impl Tables {
    pub fn new() -> Tables {
        // Canonical column enumeration order: by size, then lexicographic.
        // This order is part of the table file format (mirrored by the
        // independent Python validators).
        let mut col_dice: Vec<Vec<u8>> = vec![vec![]];
        for a in 1..=6u8 {
            col_dice.push(vec![a]);
        }
        for a in 1..=6u8 {
            for b in a..=6u8 {
                col_dice.push(vec![a, b]);
            }
        }
        for a in 1..=6u8 {
            for b in a..=6u8 {
                for c in b..=6u8 {
                    col_dice.push(vec![a, b, c]);
                }
            }
        }
        assert_eq!(col_dice.len(), N_COLS);

        let col_id_of: HashMap<Vec<u8>, u16> = col_dice
            .iter()
            .enumerate()
            .map(|(i, c)| (c.clone(), i as u16))
            .collect();
        let col_size: Vec<u8> = col_dice.iter().map(|c| c.len() as u8).collect();
        let col_score: Vec<u16> = col_dice.iter().map(|c| score_column(c)).collect();
        let col_mask: Vec<u8> = col_dice
            .iter()
            .map(|c| c.iter().fold(0u8, |m, &v| m | 1 << (v - 1)))
            .collect();

        let mut col_add = vec![[-1i32; NV]; N_COLS];
        let mut col_remove = vec![[0u16; NV]; N_COLS];
        for (i, c) in col_dice.iter().enumerate() {
            for v in 1..=6u8 {
                let vi = (v - 1) as usize;
                if c.len() < 3 {
                    let mut d = c.clone();
                    d.push(v);
                    d.sort_unstable();
                    col_add[i][vi] = col_id_of[&d] as i32;
                }
                let d: Vec<u8> = c.iter().copied().filter(|&x| x != v).collect();
                col_remove[i][vi] = col_id_of[&d];
            }
        }

        let mut pair_ab: Vec<(u16, u16)> = Vec::new();
        let mut pair_id_of: HashMap<(u16, u16), u32> = HashMap::new();
        for a in 0..N_COLS as u16 {
            for b in 0..N_COLS as u16 {
                if col_mask[a as usize] & col_mask[b as usize] == 0 {
                    pair_id_of.insert((a, b), pair_ab.len() as u32);
                    pair_ab.push((a, b));
                }
            }
        }
        assert_eq!(pair_ab.len(), N_PAIRS);

        let n = pair_ab.len();
        let mut flip = vec![0u32; n];
        let mut place = vec![[-1i32; NV]; n];
        let mut msize = vec![0u8; n];
        let mut osize = vec![0u8; n];
        let mut mscore = vec![0u16; n];
        let mut oscore = vec![0u16; n];
        for (p, &(a, b)) in pair_ab.iter().enumerate() {
            flip[p] = pair_id_of[&(b, a)];
            msize[p] = col_size[a as usize];
            osize[p] = col_size[b as usize];
            mscore[p] = col_score[a as usize];
            oscore[p] = col_score[b as usize];
            for vi in 0..NV {
                let a2 = col_add[a as usize][vi];
                if a2 >= 0 {
                    let b2 = col_remove[b as usize][vi];
                    // disjointness is preserved: a' gains v, b' loses all v
                    place[p][vi] = pair_id_of[&(a2 as u16, b2)] as i32;
                }
            }
        }

        Tables {
            col_dice,
            col_score,
            col_id_of,
            pair_ab,
            pair_id_of,
            flip,
            place,
            msize,
            osize,
            mscore,
            oscore,
        }
    }

    pub fn empty_pair(&self) -> u32 {
        let e = self.col_id_of[&Vec::new()];
        self.pair_id_of[&(e, e)]
    }

    pub fn col_string(&self, id: u16) -> String {
        let d = &self.col_dice[id as usize];
        if d.is_empty() {
            "-".to_string()
        } else {
            d.iter().map(|v| v.to_string()).collect::<Vec<_>>().join("")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts() {
        let t = Tables::new();
        assert_eq!(t.col_dice.len(), 84);
        assert_eq!(t.pair_ab.len(), 3067);
    }

    #[test]
    fn scoring_examples() {
        assert_eq!(score_column(&[]), 0);
        assert_eq!(score_column(&[4]), 4);
        assert_eq!(score_column(&[1, 2, 3]), 6);
        assert_eq!(score_column(&[5, 5, 2]), 22); // 5*4 + 2
        assert_eq!(score_column(&[6, 6]), 24);
        assert_eq!(score_column(&[6, 6, 6]), 54);
        assert_eq!(score_column(&[4, 4, 4]), 36);
    }

    #[test]
    fn place_and_destroy() {
        let t = Tables::new();
        // mover has [3], opponent has [5,5]; mover places a 5:
        // mover column -> [3,5], opponent's 5s destroyed -> []
        let a = t.col_id_of[&vec![3u8]];
        let b = t.col_id_of[&vec![5u8, 5]];
        let p = t.pair_id_of[&(a, b)];
        let q = t.place[p as usize][4]; // v=5
        assert!(q >= 0);
        let (a2, b2) = t.pair_ab[q as usize];
        assert_eq!(t.col_dice[a2 as usize], vec![3u8, 5]);
        assert_eq!(t.col_dice[b2 as usize], Vec::<u8>::new());
        // placing a value the opponent lacks destroys nothing
        let q2 = t.place[p as usize][0]; // v=1
        let (a3, b3) = t.pair_ab[q2 as usize];
        assert_eq!(t.col_dice[a3 as usize], vec![1u8, 3]);
        assert_eq!(t.col_dice[b3 as usize], vec![5u8, 5]);
        // full mover column: no placement
        let full = t.col_id_of[&vec![1u8, 2, 3]];
        let pf = t.pair_id_of[&(full, t.col_id_of[&vec![4u8]])];
        for v in 0..NV {
            assert_eq!(t.place[pf as usize][v], -1);
        }
    }

    #[test]
    fn place_closure_and_flip() {
        let t = Tables::new();
        for p in 0..t.pair_ab.len() {
            let (a, b) = t.pair_ab[p];
            assert_eq!(t.pair_ab[t.flip[p] as usize], (b, a));
            assert_eq!(t.flip[t.flip[p] as usize] as usize, p);
            let len = |id: u16| t.col_dice[id as usize].len();
            for v in 0..NV {
                let q = t.place[p][v];
                assert_eq!(q >= 0, len(a) < 3);
                if q >= 0 {
                    let (a2, b2) = t.pair_ab[q as usize];
                    assert_eq!(len(a2), len(a) + 1);
                    // opponent side never grows
                    assert!(len(b2) <= len(b));
                }
            }
        }
    }
}
