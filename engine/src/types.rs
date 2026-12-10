//! Core types: squares, pieces, moves and bitboard helpers.
//!
//! Squares are numbered a1 = 0, b1 = 1, ..., h1 = 7, a2 = 8, ..., h8 = 63.

pub type Bitboard = u64;

pub const WHITE: usize = 0;
pub const BLACK: usize = 1;

pub const PAWN: usize = 0;
pub const KNIGHT: usize = 1;
pub const BISHOP: usize = 2;
pub const ROOK: usize = 3;
pub const QUEEN: usize = 4;
pub const KING: usize = 5;

/// Mailbox value for an empty square.
pub const NO_PIECE: u8 = 12;
/// Sentinel for "no en-passant square".
pub const NO_SQ: u8 = 64;

/// Piece code used in the mailbox: color * 6 + kind (0..12).
#[inline]
pub fn piece_code(color: usize, kind: usize) -> u8 {
    (color * 6 + kind) as u8
}

#[inline]
pub fn code_color(code: u8) -> usize {
    code as usize / 6
}

#[inline]
pub fn code_kind(code: u8) -> usize {
    code as usize % 6
}

#[inline]
pub const fn bit(sq: u8) -> Bitboard {
    1u64 << sq
}

#[inline]
pub fn lsb(b: Bitboard) -> u8 {
    b.trailing_zeros() as u8
}

#[inline]
pub fn msb(b: Bitboard) -> u8 {
    63 - b.leading_zeros() as u8
}

/// Removes and returns the lowest set square.
#[inline]
pub fn pop_lsb(b: &mut Bitboard) -> u8 {
    let sq = lsb(*b);
    *b &= *b - 1;
    sq
}

pub fn sq_name(sq: u8) -> String {
    let file = (b'a' + sq % 8) as char;
    let rank = (b'1' + sq / 8) as char;
    format!("{file}{rank}")
}

pub fn parse_sq(s: &str) -> Option<u8> {
    let bytes = s.as_bytes();
    if bytes.len() != 2 {
        return None;
    }
    let file = bytes[0].checked_sub(b'a')?;
    let rank = bytes[1].checked_sub(b'1')?;
    if file < 8 && rank < 8 {
        Some(rank * 8 + file)
    } else {
        None
    }
}

/// Move flags (bit set).
pub mod flags {
    pub const QUIET: u8 = 0;
    pub const CAPTURE: u8 = 1;
    pub const DOUBLE_PUSH: u8 = 2;
    /// En-passant moves carry CAPTURE | EN_PASSANT.
    pub const EN_PASSANT: u8 = 4;
    pub const CASTLE: u8 = 8;
}

/// A move. `promo` is the promoted piece kind (KNIGHT..=QUEEN) or 0 for none;
/// 0 is safe as "none" because a pawn can never promote to a pawn.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub struct Move {
    pub from: u8,
    pub to: u8,
    pub promo: u8,
    pub flags: u8,
}

impl Move {
    pub const NULL: Move = Move {
        from: 0,
        to: 0,
        promo: 0,
        flags: 0,
    };

    #[inline]
    pub fn new(from: u8, to: u8, flags: u8) -> Self {
        Move {
            from,
            to,
            promo: 0,
            flags,
        }
    }

    #[inline]
    pub fn is_null(&self) -> bool {
        self.from == self.to
    }

    #[inline]
    pub fn is_capture(&self) -> bool {
        self.flags & flags::CAPTURE != 0
    }

    pub fn to_uci(&self) -> String {
        if self.is_null() {
            return "0000".to_string();
        }
        let mut s = format!("{}{}", sq_name(self.from), sq_name(self.to));
        if self.promo != 0 {
            s.push(['p', 'n', 'b', 'r', 'q', 'k'][self.promo as usize]);
        }
        s
    }
}
