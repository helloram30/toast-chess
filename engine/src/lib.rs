//! Toast — a UCI chess engine written from scratch.
//!
//! Layout:
//! - `types`    squares, pieces, moves, bit helpers
//! - `attacks`  precomputed attack tables and slider attacks
//! - `zobrist`  hashing keys
//! - `board`    position, FEN, make-move
//! - `movegen`  legal move generation
//! - `perft`    move-generator verification
//! - `eval`     static evaluation
//! - `search`   iterative deepening alpha-beta + quiescence + TT
//! - `uci`      Universal Chess Interface protocol loop

pub mod attacks;
pub mod board;
pub mod eval;
pub mod movegen;
pub mod perft;
pub mod search;
pub mod types;
pub mod uci;
pub mod zobrist;
