//! Zobrist hashing keys, generated deterministically at startup.

use std::sync::OnceLock;

pub struct Zobrist {
    pub pieces: [[u64; 64]; 12],
    pub castling: [u64; 16],
    pub ep_file: [u64; 8],
    pub side: u64,
}

static KEYS: OnceLock<Zobrist> = OnceLock::new();

#[inline]
pub fn keys() -> &'static Zobrist {
    KEYS.get_or_init(|| {
        // xorshift64* with a fixed seed, so hashes are reproducible across runs.
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut z = Zobrist {
            pieces: [[0; 64]; 12],
            castling: [0; 16],
            ep_file: [0; 8],
            side: 0,
        };
        for piece in z.pieces.iter_mut() {
            for k in piece.iter_mut() {
                *k = next();
            }
        }
        for k in z.castling.iter_mut() {
            *k = next();
        }
        for k in z.ep_file.iter_mut() {
            *k = next();
        }
        z.side = next();
        z
    })
}
