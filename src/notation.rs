//! Human notation for positions.
//!
//! A board is written as three `/`-separated columns (left/middle/right);
//! each column is its dice as digits, `-` (or empty) for an empty column.
//! Example: `65/2/-` = left column {6,5}, middle {2}, right empty.
//!
//! A full position is `<mover board> <opponent board>` — always from the
//! perspective of the player about to place a die.

use crate::game::Tables;

pub fn parse_board(t: &Tables, s: &str) -> Result<[u16; 3], String> {
    let cols: Vec<&str> = s.split('/').collect();
    if cols.len() != 3 {
        return Err(format!("board '{s}' must have 3 /-separated columns"));
    }
    let mut out = [0u16; 3];
    for (i, c) in cols.iter().enumerate() {
        let mut dice: Vec<u8> = vec![];
        if *c != "-" && !c.is_empty() {
            for ch in c.chars() {
                match ch.to_digit(10) {
                    Some(d) if (1..=6).contains(&d) => dice.push(d as u8),
                    _ => return Err(format!("bad die '{ch}' in column '{c}'")),
                }
            }
        }
        if dice.len() > 3 {
            return Err(format!("column '{c}' has more than 3 dice"));
        }
        dice.sort_unstable();
        out[i] = *t
            .col_id_of
            .get(&dice)
            .ok_or_else(|| format!("bad column '{c}'"))?;
    }
    Ok(out)
}

/// Parse "<mover board> <opponent board>" into per-column pair ids,
/// in board order (left, middle, right).
pub fn parse_state(t: &Tables, mover: &str, opp: &str) -> Result<[u32; 3], String> {
    let m = parse_board(t, mover)?;
    let o = parse_board(t, opp)?;
    let mut p = [0u32; 3];
    for i in 0..3 {
        p[i] = *t.pair_id_of.get(&(m[i], o[i])).ok_or_else(|| {
            format!(
                "illegal state: column {} has a value on both sides ({} vs {}) — \
                 impossible under the rules (placing v destroys opposing v's)",
                i + 1,
                t.col_string(m[i]),
                t.col_string(o[i])
            )
        })?;
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_errors() {
        let t = Tables::new();
        let p = parse_state(&t, "65/2/-", "-/33/1").unwrap();
        let (a, b) = t.pair_ab[p[0] as usize];
        assert_eq!(t.col_dice[a as usize], vec![5, 6]);
        assert_eq!(t.col_dice[b as usize], Vec::<u8>::new());
        // shared value in a facing column is illegal
        assert!(parse_state(&t, "5/-/-", "5/-/-").is_err());
        // malformed inputs
        assert!(parse_board(&t, "1/2").is_err());
        assert!(parse_board(&t, "7/-/-").is_err());
        assert!(parse_board(&t, "1111/-/-").is_err());
    }
}
