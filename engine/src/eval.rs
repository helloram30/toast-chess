//! Static evaluation: material + piece-square tables, with the king table
//! tapered between middlegame and endgame by remaining material.
//!
//! Tables are the "Simplified Evaluation Function" values from the Chess
//! Programming Wiki — a deliberately simple baseline. Replacing this with
//! tuned PeSTO tables or an NNUE network is on the roadmap.
//!
//! Tables are written from White's view with a8 at index 0, so a White piece
//! on `sq` reads index `sq ^ 56` and a Black piece reads index `sq`.

use crate::board::Board;
use crate::types::*;

pub const VALUE: [i32; 6] = [100, 320, 330, 500, 900, 0];
const PHASE: [i32; 6] = [0, 1, 1, 2, 4, 0];
const MAX_PHASE: i32 = 24;
const BISHOP_PAIR: i32 = 30;

#[rustfmt::skip]
const PAWN_T: [i32; 64] = [
     0,  0,  0,  0,  0,  0,  0,  0,
    50, 50, 50, 50, 50, 50, 50, 50,
    10, 10, 20, 30, 30, 20, 10, 10,
     5,  5, 10, 25, 25, 10,  5,  5,
     0,  0,  0, 20, 20,  0,  0,  0,
     5, -5,-10,  0,  0,-10, -5,  5,
     5, 10, 10,-20,-20, 10, 10,  5,
     0,  0,  0,  0,  0,  0,  0,  0,
];

#[rustfmt::skip]
const KNIGHT_T: [i32; 64] = [
    -50,-40,-30,-30,-30,-30,-40,-50,
    -40,-20,  0,  0,  0,  0,-20,-40,
    -30,  0, 10, 15, 15, 10,  0,-30,
    -30,  5, 15, 20, 20, 15,  5,-30,
    -30,  0, 15, 20, 20, 15,  0,-30,
    -30,  5, 10, 15, 15, 10,  5,-30,
    -40,-20,  0,  5,  5,  0,-20,-40,
    -50,-40,-30,-30,-30,-30,-40,-50,
];

#[rustfmt::skip]
const BISHOP_T: [i32; 64] = [
    -20,-10,-10,-10,-10,-10,-10,-20,
    -10,  0,  0,  0,  0,  0,  0,-10,
    -10,  0,  5, 10, 10,  5,  0,-10,
    -10,  5,  5, 10, 10,  5,  5,-10,
    -10,  0, 10, 10, 10, 10,  0,-10,
    -10, 10, 10, 10, 10, 10, 10,-10,
    -10,  5,  0,  0,  0,  0,  5,-10,
    -20,-10,-10,-10,-10,-10,-10,-20,
];

#[rustfmt::skip]
const ROOK_T: [i32; 64] = [
     0,  0,  0,  0,  0,  0,  0,  0,
     5, 10, 10, 10, 10, 10, 10,  5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
    -5,  0,  0,  0,  0,  0,  0, -5,
     0,  0,  0,  5,  5,  0,  0,  0,
];

#[rustfmt::skip]
const QUEEN_T: [i32; 64] = [
    -20,-10,-10, -5, -5,-10,-10,-20,
    -10,  0,  0,  0,  0,  0,  0,-10,
    -10,  0,  5,  5,  5,  5,  0,-10,
     -5,  0,  5,  5,  5,  5,  0, -5,
      0,  0,  5,  5,  5,  5,  0, -5,
    -10,  5,  5,  5,  5,  5,  0,-10,
    -10,  0,  5,  0,  0,  0,  0,-10,
    -20,-10,-10, -5, -5,-10,-10,-20,
];

#[rustfmt::skip]
const KING_MG: [i32; 64] = [
    -30,-40,-40,-50,-50,-40,-40,-30,
    -30,-40,-40,-50,-50,-40,-40,-30,
    -30,-40,-40,-50,-50,-40,-40,-30,
    -30,-40,-40,-50,-50,-40,-40,-30,
    -20,-30,-30,-40,-40,-30,-30,-20,
    -10,-20,-20,-20,-20,-20,-20,-10,
     20, 20,  0,  0,  0,  0, 20, 20,
     20, 30, 10,  0,  0, 10, 30, 20,
];

#[rustfmt::skip]
const KING_EG: [i32; 64] = [
    -50,-40,-30,-20,-20,-30,-40,-50,
    -30,-20,-10,  0,  0,-10,-20,-30,
    -30,-10, 20, 30, 30, 20,-10,-30,
    -30,-10, 30, 40, 40, 30,-10,-30,
    -30,-10, 30, 40, 40, 30,-10,-30,
    -30,-10, 20, 30, 30, 20,-10,-30,
    -30,-30,  0,  0,  0,  0,-30,-30,
    -50,-30,-30,-30,-30,-30,-30,-50,
];

const PST: [&[i32; 64]; 5] = [&PAWN_T, &KNIGHT_T, &BISHOP_T, &ROOK_T, &QUEEN_T];

#[inline]
fn table_index(color: usize, sq: u8) -> usize {
    if color == WHITE {
        (sq ^ 56) as usize
    } else {
        sq as usize
    }
}

/// Evaluation in centipawns from the side to move's point of view.
pub fn evaluate(b: &Board) -> i32 {
    let mut score = [0i32; 2];
    let mut phase = 0;
    for color in [WHITE, BLACK] {
        for kind in PAWN..KING {
            let mut bb = b.pieces[color][kind];
            while bb != 0 {
                let sq = pop_lsb(&mut bb);
                score[color] += VALUE[kind] + PST[kind][table_index(color, sq)];
                phase += PHASE[kind];
            }
        }
        if b.pieces[color][BISHOP].count_ones() >= 2 {
            score[color] += BISHOP_PAIR;
        }
    }
    let phase = phase.min(MAX_PHASE);
    for color in [WHITE, BLACK] {
        let idx = table_index(color, b.king_sq(color));
        score[color] += (KING_MG[idx] * phase + KING_EG[idx] * (MAX_PHASE - phase)) / MAX_PHASE;
    }
    let white_pov = score[WHITE] - score[BLACK];
    if b.side == WHITE {
        white_pov
    } else {
        -white_pov
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startpos_is_balanced() {
        assert_eq!(evaluate(&Board::startpos()), 0);
    }

    #[test]
    fn eval_is_color_symmetric() {
        // Same position mirrored with colors swapped must score identically.
        let a = Board::from_fen("r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3")
            .unwrap();
        let b = Board::from_fen("rnbqkb1r/pppp1ppp/5n2/4p3/4P3/2N5/PPPP1PPP/R1BQKBNR b KQkq - 2 3")
            .unwrap();
        assert_eq!(evaluate(&a), evaluate(&b));
    }
}
