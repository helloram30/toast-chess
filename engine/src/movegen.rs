//! Move generation: pseudo-legal generation, then a legality filter that
//! makes each move and rejects those that leave our king attacked.

use crate::attacks::*;
use crate::board::*;
use crate::types::*;

const PROMOS: [usize; 4] = [QUEEN, ROOK, BISHOP, KNIGHT];

/// Generates pseudo-legal moves. With `captures_only`, generates captures and
/// promotions only (used by quiescence search).
pub fn pseudo_moves(b: &Board, out: &mut Vec<Move>, captures_only: bool) {
    let t = tables();
    let us = b.side;
    let them = us ^ 1;
    let occ = b.all();
    let enemy = b.occ[them];
    let targets_mask = if captures_only { enemy } else { !b.occ[us] };

    // Pawns
    let (push, start_rank, promo_rank): (i8, u8, u8) =
        if us == WHITE { (8, 1, 7) } else { (-8, 6, 0) };
    let add_pawn = |out: &mut Vec<Move>, from: u8, to: u8, fl: u8| {
        if to / 8 == promo_rank {
            for p in PROMOS {
                out.push(Move {
                    from,
                    to,
                    promo: p as u8,
                    flags: fl,
                });
            }
        } else {
            out.push(Move::new(from, to, fl));
        }
    };
    let mut pawns = b.pieces[us][PAWN];
    while pawns != 0 {
        let from = pop_lsb(&mut pawns);
        let to = (from as i8 + push) as u8;
        if occ & bit(to) == 0 && (!captures_only || to / 8 == promo_rank) {
            add_pawn(out, from, to, flags::QUIET);
            if !captures_only && from / 8 == start_rank {
                let to2 = (to as i8 + push) as u8;
                if occ & bit(to2) == 0 {
                    out.push(Move::new(from, to2, flags::DOUBLE_PUSH));
                }
            }
        }
        let mut caps = t.pawn[us][from as usize] & enemy;
        while caps != 0 {
            let to = pop_lsb(&mut caps);
            add_pawn(out, from, to, flags::CAPTURE);
        }
        if b.ep != NO_SQ && t.pawn[us][from as usize] & bit(b.ep) != 0 {
            out.push(Move::new(from, b.ep, flags::CAPTURE | flags::EN_PASSANT));
        }
    }

    // Pieces
    for kind in KNIGHT..=KING {
        let mut bb = b.pieces[us][kind];
        while bb != 0 {
            let from = pop_lsb(&mut bb);
            let attacks = match kind {
                KNIGHT => t.knight[from as usize],
                BISHOP => bishop_attacks(from, occ),
                ROOK => rook_attacks(from, occ),
                QUEEN => queen_attacks(from, occ),
                _ => t.king[from as usize],
            };
            let mut targets = attacks & targets_mask;
            while targets != 0 {
                let to = pop_lsb(&mut targets);
                let fl = if enemy & bit(to) != 0 {
                    flags::CAPTURE
                } else {
                    flags::QUIET
                };
                out.push(Move::new(from, to, fl));
            }
        }
    }

    // Castling (never while in check, never through or into check)
    if !captures_only && b.castling != 0 && !b.in_check() {
        let (k_right, q_right, king, rank_base) = if us == WHITE {
            (WK, WQ, 4u8, 0u8)
        } else {
            (BK, BQ, 60u8, 56u8)
        };
        let rooks = b.pieces[us][ROOK];
        if b.castling & k_right != 0
            && rooks & bit(rank_base + 7) != 0
            && occ & (bit(rank_base + 5) | bit(rank_base + 6)) == 0
            && !b.is_attacked(rank_base + 5, them)
            && !b.is_attacked(rank_base + 6, them)
        {
            out.push(Move::new(king, rank_base + 6, flags::CASTLE));
        }
        if b.castling & q_right != 0
            && rooks & bit(rank_base) != 0
            && occ & (bit(rank_base + 1) | bit(rank_base + 2) | bit(rank_base + 3)) == 0
            && !b.is_attacked(rank_base + 3, them)
            && !b.is_attacked(rank_base + 2, them)
        {
            out.push(Move::new(king, rank_base + 2, flags::CASTLE));
        }
    }
}

fn filter_legal(b: &Board, pseudo: Vec<Move>) -> Vec<Move> {
    let us = b.side;
    pseudo
        .into_iter()
        .filter(|&m| {
            let mut nb = *b;
            nb.make_move(m);
            !nb.is_attacked(nb.king_sq(us), us ^ 1)
        })
        .collect()
}

pub fn legal_moves(b: &Board) -> Vec<Move> {
    let mut v = Vec::with_capacity(64);
    pseudo_moves(b, &mut v, false);
    filter_legal(b, v)
}

pub fn legal_captures(b: &Board) -> Vec<Move> {
    let mut v = Vec::with_capacity(32);
    pseudo_moves(b, &mut v, true);
    filter_legal(b, v)
}

/// Finds the legal move matching a UCI string like "e2e4" or "e7e8q".
pub fn parse_uci_move(b: &Board, s: &str) -> Option<Move> {
    legal_moves(b).into_iter().find(|m| m.to_uci() == s)
}
