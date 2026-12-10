//! Precomputed attack tables.
//!
//! Leapers (knight, king, pawn) use direct lookup tables. Sliders use the
//! "classical" ray approach: take the ray in each direction, find the first
//! blocker with lsb/msb, and cut the ray behind it. Simple and correct;
//! magic bitboards are a good later upgrade (see docs/ROADMAP.md).

use crate::types::*;
use std::sync::OnceLock;

pub struct Tables {
    pub knight: [Bitboard; 64],
    pub king: [Bitboard; 64],
    /// pawn[color][sq] = squares a pawn of `color` on `sq` attacks.
    pub pawn: [[Bitboard; 64]; 2],
    /// rays[dir][sq], excluding `sq` itself. Directions 0..4 increase the
    /// square index (N, E, NE, NW); 4..8 decrease it (S, W, SE, SW).
    pub rays: [[Bitboard; 64]; 8],
}

const DIRS: [(i8, i8); 8] = [
    (0, 1),   // N  +8
    (1, 0),   // E  +1
    (1, 1),   // NE +9
    (-1, 1),  // NW +7
    (0, -1),  // S  -8
    (-1, 0),  // W  -1
    (1, -1),  // SE -7
    (-1, -1), // SW -9
];

static TABLES: OnceLock<Tables> = OnceLock::new();

#[inline]
pub fn tables() -> &'static Tables {
    TABLES.get_or_init(init)
}

fn on_board(f: i8, r: i8) -> bool {
    (0..8).contains(&f) && (0..8).contains(&r)
}

fn sq_of(f: i8, r: i8) -> u8 {
    (r * 8 + f) as u8
}

fn init() -> Tables {
    let mut t = Tables {
        knight: [0; 64],
        king: [0; 64],
        pawn: [[0; 64]; 2],
        rays: [[0; 64]; 8],
    };
    let knight_offsets = [
        (1, 2),
        (2, 1),
        (2, -1),
        (1, -2),
        (-1, -2),
        (-2, -1),
        (-2, 1),
        (-1, 2),
    ];
    for sq in 0..64u8 {
        let f = (sq % 8) as i8;
        let r = (sq / 8) as i8;
        for (df, dr) in knight_offsets {
            if on_board(f + df, r + dr) {
                t.knight[sq as usize] |= bit(sq_of(f + df, r + dr));
            }
        }
        for (df, dr) in DIRS {
            if on_board(f + df, r + dr) {
                t.king[sq as usize] |= bit(sq_of(f + df, r + dr));
            }
        }
        for df in [-1, 1] {
            if on_board(f + df, r + 1) {
                t.pawn[WHITE][sq as usize] |= bit(sq_of(f + df, r + 1));
            }
            if on_board(f + df, r - 1) {
                t.pawn[BLACK][sq as usize] |= bit(sq_of(f + df, r - 1));
            }
        }
        for (d, (df, dr)) in DIRS.iter().enumerate() {
            let (mut cf, mut cr) = (f + df, r + dr);
            while on_board(cf, cr) {
                t.rays[d][sq as usize] |= bit(sq_of(cf, cr));
                cf += df;
                cr += dr;
            }
        }
    }
    t
}

#[inline]
fn slide(sq: u8, occ: Bitboard, pos_dirs: [usize; 2], neg_dirs: [usize; 2]) -> Bitboard {
    let t = tables();
    let mut attacks = 0;
    for d in pos_dirs {
        let ray = t.rays[d][sq as usize];
        let blockers = ray & occ;
        attacks |= if blockers != 0 {
            ray ^ t.rays[d][lsb(blockers) as usize]
        } else {
            ray
        };
    }
    for d in neg_dirs {
        let ray = t.rays[d][sq as usize];
        let blockers = ray & occ;
        attacks |= if blockers != 0 {
            ray ^ t.rays[d][msb(blockers) as usize]
        } else {
            ray
        };
    }
    attacks
}

#[inline]
pub fn bishop_attacks(sq: u8, occ: Bitboard) -> Bitboard {
    slide(sq, occ, [2, 3], [6, 7])
}

#[inline]
pub fn rook_attacks(sq: u8, occ: Bitboard) -> Bitboard {
    slide(sq, occ, [0, 1], [4, 5])
}

#[inline]
pub fn queen_attacks(sq: u8, occ: Bitboard) -> Bitboard {
    bishop_attacks(sq, occ) | rook_attacks(sq, occ)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knight_in_corner_has_two_moves() {
        assert_eq!(tables().knight[0].count_ones(), 2);
    }

    #[test]
    fn rook_stops_at_blocker() {
        // Rook on a1, blocker on a4: attacks a2, a3, a4 and b1..h1.
        let occ = bit(parse_sq("a4").unwrap());
        let a = rook_attacks(0, occ);
        assert_eq!(a.count_ones(), 3 + 7);
        assert!(a & bit(parse_sq("a4").unwrap()) != 0);
        assert!(a & bit(parse_sq("a5").unwrap()) == 0);
    }
}
