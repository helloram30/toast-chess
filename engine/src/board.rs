//! Board representation: bitboards per piece plus a mailbox for O(1)
//! "what's on this square" lookups. Uses copy-make: `Board` is `Copy`, so the
//! search clones the board and calls `make_move` instead of writing unmake.

use crate::attacks::*;
use crate::types::*;
use crate::zobrist::keys;

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// Castling rights bits.
pub const WK: u8 = 1;
pub const WQ: u8 = 2;
pub const BK: u8 = 4;
pub const BQ: u8 = 8;

/// Rights that survive a move touching each square (king/rook home squares).
const CASTLE_MASK: [u8; 64] = {
    let mut m = [15u8; 64];
    m[0] = 15 & !WQ; // a1
    m[4] = 15 & !(WK | WQ); // e1
    m[7] = 15 & !WK; // h1
    m[56] = 15 & !BQ; // a8
    m[60] = 15 & !(BK | BQ); // e8
    m[63] = 15 & !BK; // h8
    m
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Board {
    pub pieces: [[Bitboard; 6]; 2],
    pub occ: [Bitboard; 2],
    pub mailbox: [u8; 64],
    pub side: usize,
    pub castling: u8,
    /// En-passant target square, or NO_SQ. Only set when a capture is
    /// actually possible, so equal positions hash equally.
    pub ep: u8,
    pub halfmove: u16,
    pub fullmove: u16,
    pub hash: u64,
}

impl Board {
    fn empty() -> Self {
        Board {
            pieces: [[0; 6]; 2],
            occ: [0; 2],
            mailbox: [NO_PIECE; 64],
            side: WHITE,
            castling: 0,
            ep: NO_SQ,
            halfmove: 0,
            fullmove: 1,
            hash: 0,
        }
    }

    pub fn startpos() -> Self {
        Self::from_fen(START_FEN).expect("start FEN is valid")
    }

    #[inline]
    pub fn all(&self) -> Bitboard {
        self.occ[WHITE] | self.occ[BLACK]
    }

    #[inline]
    fn put(&mut self, color: usize, kind: usize, sq: u8) {
        let b = bit(sq);
        let code = piece_code(color, kind);
        self.pieces[color][kind] |= b;
        self.occ[color] |= b;
        self.mailbox[sq as usize] = code;
        self.hash ^= keys().pieces[code as usize][sq as usize];
    }

    #[inline]
    fn remove(&mut self, color: usize, kind: usize, sq: u8) {
        let b = bit(sq);
        let code = piece_code(color, kind);
        self.pieces[color][kind] &= !b;
        self.occ[color] &= !b;
        self.mailbox[sq as usize] = NO_PIECE;
        self.hash ^= keys().pieces[code as usize][sq as usize];
    }

    #[inline]
    pub fn king_sq(&self, color: usize) -> u8 {
        lsb(self.pieces[color][KING])
    }

    /// Is `sq` attacked by any piece of color `by`?
    pub fn is_attacked(&self, sq: u8, by: usize) -> bool {
        let t = tables();
        let p = &self.pieces[by];
        let s = sq as usize;
        // A pawn of `by` attacks sq iff a pawn of the other color on sq would attack it.
        if t.pawn[by ^ 1][s] & p[PAWN] != 0 {
            return true;
        }
        if t.knight[s] & p[KNIGHT] != 0 || t.king[s] & p[KING] != 0 {
            return true;
        }
        let occ = self.all();
        if bishop_attacks(sq, occ) & (p[BISHOP] | p[QUEEN]) != 0 {
            return true;
        }
        rook_attacks(sq, occ) & (p[ROOK] | p[QUEEN]) != 0
    }

    #[inline]
    pub fn in_check(&self) -> bool {
        self.is_attacked(self.king_sq(self.side), self.side ^ 1)
    }

    /// True if a pawn of `capturer` could take en passant on `ep_sq`.
    fn ep_capturable(&self, ep_sq: u8, capturer: usize) -> bool {
        tables().pawn[capturer ^ 1][ep_sq as usize] & self.pieces[capturer][PAWN] != 0
    }

    /// Applies a (pseudo-)legal move. Legality is checked by the caller.
    pub fn make_move(&mut self, m: Move) {
        let z = keys();
        let us = self.side;
        let them = us ^ 1;
        let kind = code_kind(self.mailbox[m.from as usize]);

        if self.ep != NO_SQ {
            self.hash ^= z.ep_file[(self.ep % 8) as usize];
            self.ep = NO_SQ;
        }
        self.hash ^= z.castling[self.castling as usize];

        if m.flags & flags::EN_PASSANT != 0 {
            let cap = if us == WHITE { m.to - 8 } else { m.to + 8 };
            self.remove(them, PAWN, cap);
        } else if m.flags & flags::CAPTURE != 0 {
            let victim = code_kind(self.mailbox[m.to as usize]);
            self.remove(them, victim, m.to);
        }

        self.remove(us, kind, m.from);
        let placed = if m.promo != 0 { m.promo as usize } else { kind };
        self.put(us, placed, m.to);

        if m.flags & flags::CASTLE != 0 {
            let (rook_from, rook_to) = match m.to {
                6 => (7, 5),
                2 => (0, 3),
                62 => (63, 61),
                58 => (56, 59),
                _ => unreachable!("bad castle target"),
            };
            self.remove(us, ROOK, rook_from);
            self.put(us, ROOK, rook_to);
        }

        if m.flags & flags::DOUBLE_PUSH != 0 {
            let ep_sq = (m.from + m.to) / 2;
            if self.ep_capturable(ep_sq, them) {
                self.ep = ep_sq;
                self.hash ^= z.ep_file[(ep_sq % 8) as usize];
            }
        }

        self.castling &= CASTLE_MASK[m.from as usize] & CASTLE_MASK[m.to as usize];
        self.hash ^= z.castling[self.castling as usize];

        if kind == PAWN || m.is_capture() {
            self.halfmove = 0;
        } else {
            self.halfmove += 1;
        }
        if us == BLACK {
            self.fullmove += 1;
        }
        self.side = them;
        self.hash ^= z.side;
    }

    /// Recomputes the hash from scratch (used to validate incremental updates).
    pub fn compute_hash(&self) -> u64 {
        let z = keys();
        let mut h = 0;
        for sq in 0..64 {
            let code = self.mailbox[sq];
            if code != NO_PIECE {
                h ^= z.pieces[code as usize][sq];
            }
        }
        h ^= z.castling[self.castling as usize];
        if self.ep != NO_SQ {
            h ^= z.ep_file[(self.ep % 8) as usize];
        }
        if self.side == BLACK {
            h ^= z.side;
        }
        h
    }

    pub fn from_fen(fen: &str) -> Result<Self, String> {
        let parts: Vec<&str> = fen.split_whitespace().collect();
        if parts.len() < 4 {
            return Err(format!("FEN needs at least 4 fields: {fen}"));
        }
        let mut b = Board::empty();

        let mut rank: i32 = 7;
        let mut file: i32 = 0;
        for c in parts[0].chars() {
            match c {
                '/' => {
                    rank -= 1;
                    file = 0;
                }
                '1'..='8' => file += c as i32 - '0' as i32,
                _ => {
                    let color = if c.is_ascii_uppercase() { WHITE } else { BLACK };
                    let kind = match c.to_ascii_lowercase() {
                        'p' => PAWN,
                        'n' => KNIGHT,
                        'b' => BISHOP,
                        'r' => ROOK,
                        'q' => QUEEN,
                        'k' => KING,
                        _ => return Err(format!("bad piece '{c}'")),
                    };
                    if !(0..8).contains(&rank) || !(0..8).contains(&file) {
                        return Err("piece placement out of range".into());
                    }
                    b.put(color, kind, (rank * 8 + file) as u8);
                    file += 1;
                }
            }
        }
        if b.pieces[WHITE][KING].count_ones() != 1 || b.pieces[BLACK][KING].count_ones() != 1 {
            return Err("each side needs exactly one king".into());
        }

        b.side = match parts[1] {
            "w" => WHITE,
            "b" => BLACK,
            s => return Err(format!("bad side to move '{s}'")),
        };

        for c in parts[2].chars() {
            b.castling |= match c {
                'K' => WK,
                'Q' => WQ,
                'k' => BK,
                'q' => BQ,
                '-' => 0,
                _ => return Err(format!("bad castling char '{c}'")),
            };
        }

        if parts[3] != "-" {
            let sq = parse_sq(parts[3]).ok_or("bad en-passant square")?;
            if b.ep_capturable(sq, b.side) {
                b.ep = sq;
            }
        }

        b.halfmove = parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);
        b.fullmove = parts.get(5).and_then(|s| s.parse().ok()).unwrap_or(1);
        b.hash = b.compute_hash();
        Ok(b)
    }

    pub fn to_fen(&self) -> String {
        let mut s = String::new();
        for rank in (0..8).rev() {
            let mut empty = 0;
            for file in 0..8 {
                let code = self.mailbox[rank * 8 + file];
                if code == NO_PIECE {
                    empty += 1;
                    continue;
                }
                if empty > 0 {
                    s.push_str(&empty.to_string());
                    empty = 0;
                }
                let ch = ['p', 'n', 'b', 'r', 'q', 'k'][code_kind(code)];
                s.push(if code_color(code) == WHITE {
                    ch.to_ascii_uppercase()
                } else {
                    ch
                });
            }
            if empty > 0 {
                s.push_str(&empty.to_string());
            }
            if rank > 0 {
                s.push('/');
            }
        }
        s.push_str(if self.side == WHITE { " w " } else { " b " });
        if self.castling == 0 {
            s.push('-');
        } else {
            for (flag, ch) in [(WK, 'K'), (WQ, 'Q'), (BK, 'k'), (BQ, 'q')] {
                if self.castling & flag != 0 {
                    s.push(ch);
                }
            }
        }
        s.push(' ');
        if self.ep == NO_SQ {
            s.push('-');
        } else {
            s.push_str(&sq_name(self.ep));
        }
        s.push_str(&format!(" {} {}", self.halfmove, self.fullmove));
        s
    }

    /// ASCII diagram for debugging (`d` command).
    pub fn pretty(&self) -> String {
        let mut s = String::new();
        for rank in (0..8).rev() {
            s.push_str(&format!("{} ", rank + 1));
            for file in 0..8 {
                let code = self.mailbox[rank * 8 + file];
                let ch = if code == NO_PIECE {
                    '.'
                } else {
                    let c = ['p', 'n', 'b', 'r', 'q', 'k'][code_kind(code)];
                    if code_color(code) == WHITE {
                        c.to_ascii_uppercase()
                    } else {
                        c
                    }
                };
                s.push(ch);
                s.push(' ');
            }
            s.push('\n');
        }
        s.push_str("  a b c d e f g h\n");
        s.push_str(&format!(
            "FEN: {}\nHash: {:016x}\n",
            self.to_fen(),
            self.hash
        ));
        s
    }
}
