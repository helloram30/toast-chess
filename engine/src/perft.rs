//! Perft: counts leaf nodes of the legal move tree to a fixed depth.
//! Comparing against known counts is the standard way to prove a move
//! generator correct (castling, en passant, promotions, pins, checks).

use crate::board::Board;
use crate::movegen::legal_moves;

pub fn perft(b: &Board, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let moves = legal_moves(b);
    if depth == 1 {
        return moves.len() as u64;
    }
    moves
        .into_iter()
        .map(|m| {
            let mut nb = *b;
            nb.make_move(m);
            perft(&nb, depth - 1)
        })
        .sum()
}

/// Per-move breakdown, handy for bisecting a perft mismatch against Stockfish's `go perft`.
pub fn divide(b: &Board, depth: u32) -> Vec<(String, u64)> {
    legal_moves(b)
        .into_iter()
        .map(|m| {
            let mut nb = *b;
            nb.make_move(m);
            (m.to_uci(), perft(&nb, depth.saturating_sub(1)))
        })
        .collect()
}
