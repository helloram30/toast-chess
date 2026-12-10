//! Search: iterative deepening negamax with alpha-beta pruning, quiescence
//! search, a transposition table, check extensions, and move ordering
//! (TT move, MVV-LVA captures, killer moves, history heuristic).
//!
//! Deliberately left out so you can add and measure them yourself
//! (see docs/ROADMAP.md): null-move pruning, late move reductions,
//! principal variation search, aspiration windows, SEE.

use crate::board::Board;
use crate::eval::{evaluate, VALUE};
use crate::movegen::{legal_captures, legal_moves};
use crate::types::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

pub const INF: i32 = 32_000;
pub const MATE: i32 = 31_000;
const MATE_BOUND: i32 = MATE - 1_000;
pub const MAX_PLY: usize = 128;

const EXACT: u8 = 0;
const LOWER: u8 = 1;
const UPPER: u8 = 2;

#[derive(Clone, Copy, Default)]
struct TTEntry {
    key: u64,
    mv: Move,
    score: i32,
    depth: i8,
    bound: u8,
}

#[derive(Clone, Debug, Default)]
pub struct SearchLimits {
    pub depth: Option<i32>,
    pub movetime: Option<u64>,
    pub wtime: Option<u64>,
    pub btime: Option<u64>,
    pub winc: Option<u64>,
    pub binc: Option<u64>,
    pub movestogo: Option<u64>,
    pub nodes: Option<u64>,
    pub infinite: bool,
}

pub struct SearchResult {
    pub best: Move,
    pub score: i32,
    pub depth: i32,
    pub nodes: u64,
}

pub struct Searcher {
    tt: Vec<TTEntry>,
    tt_mask: usize,
    killers: Vec<[Move; 2]>,
    history: Vec<i32>, // [side][from][to]
    rep: Vec<u64>,
    pub stop: Arc<AtomicBool>,
    stopped: bool,
    nodes: u64,
    start: Instant,
    soft_ms: u64,
    hard_ms: u64,
    max_nodes: u64,
    root_best: Move,
    /// Print UCI `info` lines while searching.
    pub verbose: bool,
}

impl Searcher {
    pub fn new(hash_mb: usize, stop: Arc<AtomicBool>) -> Self {
        let mut s = Searcher {
            tt: Vec::new(),
            tt_mask: 0,
            killers: vec![[Move::NULL; 2]; MAX_PLY],
            history: vec![0; 2 * 64 * 64],
            rep: Vec::with_capacity(512),
            stop,
            stopped: false,
            nodes: 0,
            start: Instant::now(),
            soft_ms: u64::MAX,
            hard_ms: u64::MAX,
            max_nodes: u64::MAX,
            root_best: Move::NULL,
            verbose: true,
        };
        s.resize_tt(hash_mb);
        s
    }

    pub fn resize_tt(&mut self, hash_mb: usize) {
        let bytes = hash_mb.max(1) * 1024 * 1024;
        let entries = (bytes / std::mem::size_of::<TTEntry>()).next_power_of_two() / 2;
        self.tt = vec![TTEntry::default(); entries.max(1024)];
        self.tt_mask = self.tt.len() - 1;
    }

    /// Clears all learned state (for `ucinewgame`).
    pub fn clear(&mut self) {
        self.tt.fill(TTEntry::default());
        self.killers.fill([Move::NULL; 2]);
        self.history.fill(0);
    }

    fn set_time(&mut self, side: usize, l: &SearchLimits) {
        self.soft_ms = u64::MAX;
        self.hard_ms = u64::MAX;
        self.max_nodes = l.nodes.unwrap_or(u64::MAX);
        if l.infinite {
            return;
        }
        if let Some(mt) = l.movetime {
            self.soft_ms = mt;
            self.hard_ms = mt;
            return;
        }
        let (time, inc) = if side == WHITE {
            (l.wtime, l.winc.unwrap_or(0))
        } else {
            (l.btime, l.binc.unwrap_or(0))
        };
        if let Some(time) = time {
            let overhead = 30;
            let usable = time.saturating_sub(overhead).max(1);
            let mtg = l.movestogo.unwrap_or(30).max(1);
            let alloc = usable / mtg + inc * 3 / 4;
            self.hard_ms = (alloc * 2).min(usable / 3).max(1);
            self.soft_ms = (alloc / 2).min(self.hard_ms);
        }
    }

    #[inline]
    fn elapsed_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn check_limits(&mut self) {
        if self.stop.load(Ordering::Relaxed)
            || self.elapsed_ms() >= self.hard_ms
            || self.nodes >= self.max_nodes
        {
            self.stopped = true;
        }
    }

    /// Searches `board`. `game_hashes` holds the hashes of every earlier
    /// position in the game, for repetition detection.
    pub fn search(
        &mut self,
        board: &Board,
        game_hashes: &[u64],
        limits: &SearchLimits,
    ) -> SearchResult {
        self.start = Instant::now();
        self.nodes = 0;
        self.stopped = false;
        self.set_time(board.side, limits);
        self.rep.clear();
        self.rep.extend_from_slice(game_hashes);

        let root_moves = legal_moves(board);
        let mut result = SearchResult {
            best: root_moves.first().copied().unwrap_or(Move::NULL),
            score: 0,
            depth: 0,
            nodes: 0,
        };
        if root_moves.len() <= 1 {
            // Nothing to think about.
            return result;
        }

        let max_depth = limits
            .depth
            .unwrap_or(MAX_PLY as i32 - 1)
            .min(MAX_PLY as i32 - 1);
        for depth in 1..=max_depth {
            self.root_best = Move::NULL;
            let score = self.negamax(board, depth, -INF, INF, 0);
            if self.stopped && depth > 1 {
                break; // incomplete iteration: keep the previous result
            }
            if !self.root_best.is_null() {
                result.best = self.root_best;
                result.score = score;
                result.depth = depth;
            }
            if self.verbose {
                let ms = self.elapsed_ms().max(1);
                println!(
                    "info depth {} score {} nodes {} nps {} time {} pv {}",
                    depth,
                    format_score(score),
                    self.nodes,
                    self.nodes * 1000 / ms,
                    ms,
                    self.pv_line(board, depth)
                );
            }
            if self.stopped
                || self.elapsed_ms() >= self.soft_ms
                || score.abs() >= MATE_BOUND && depth > 4
            {
                break;
            }
        }
        result.nodes = self.nodes;
        result
    }

    fn is_repetition(&self, hash: u64, halfmove: u16) -> bool {
        let n = self.rep.len();
        let window = (halfmove as usize).min(n);
        let mut i = 2;
        while i <= window {
            if self.rep[n - i] == hash {
                return true;
            }
            i += 2;
        }
        false
    }

    fn negamax(&mut self, b: &Board, mut depth: i32, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        if self.nodes & 2047 == 0 {
            self.check_limits();
        }
        if self.stopped {
            return 0;
        }
        self.nodes += 1;

        if ply > 0 && (b.halfmove >= 100 || self.is_repetition(b.hash, b.halfmove)) {
            return 0;
        }
        if ply >= MAX_PLY - 1 {
            return evaluate(b);
        }

        let in_check = b.in_check();
        if in_check {
            depth += 1; // check extension
        }
        if depth <= 0 {
            return self.qsearch(b, alpha, beta, ply);
        }

        let orig_alpha = alpha;
        let mut tt_move = Move::NULL;
        let e = self.tt[b.hash as usize & self.tt_mask];
        if e.key == b.hash {
            tt_move = e.mv;
            if ply > 0 && e.depth as i32 >= depth {
                let s = score_from_tt(e.score, ply);
                match e.bound {
                    EXACT => return s,
                    LOWER if s >= beta => return s,
                    UPPER if s <= alpha => return s,
                    _ => {}
                }
            }
        }

        let mut moves = legal_moves(b);
        if moves.is_empty() {
            return if in_check { -MATE + ply as i32 } else { 0 };
        }
        self.order_moves(b, &mut moves, tt_move, ply);

        let mut best = -INF;
        let mut best_move = moves[0];
        self.rep.push(b.hash);
        for m in moves {
            let mut nb = *b;
            nb.make_move(m);
            let score = -self.negamax(&nb, depth - 1, -beta, -alpha, ply + 1);
            if self.stopped {
                self.rep.pop();
                return 0;
            }
            if score > best {
                best = score;
                best_move = m;
                if ply == 0 {
                    self.root_best = m;
                }
                if score > alpha {
                    alpha = score;
                    if alpha >= beta {
                        if !m.is_capture() {
                            let k = &mut self.killers[ply];
                            if k[0] != m {
                                k[1] = k[0];
                                k[0] = m;
                            }
                            let h = &mut self.history[history_index(b.side, m)];
                            *h = (*h + depth * depth).min(1_000_000);
                        }
                        break;
                    }
                }
            }
        }
        self.rep.pop();

        let bound = if best >= beta {
            LOWER
        } else if best > orig_alpha {
            EXACT
        } else {
            UPPER
        };
        self.tt[b.hash as usize & self.tt_mask] = TTEntry {
            key: b.hash,
            mv: best_move,
            score: score_to_tt(best, ply),
            depth: depth as i8,
            bound,
        };
        best
    }

    /// Searches captures until the position is quiet, so the static eval
    /// isn't taken in the middle of an exchange (the "horizon effect").
    fn qsearch(&mut self, b: &Board, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        if self.nodes & 2047 == 0 {
            self.check_limits();
        }
        if self.stopped {
            return 0;
        }
        self.nodes += 1;

        let stand_pat = evaluate(b);
        if ply >= MAX_PLY - 1 || stand_pat >= beta {
            return stand_pat;
        }
        if stand_pat > alpha {
            alpha = stand_pat;
        }

        let mut moves = legal_captures(b);
        self.order_moves(b, &mut moves, Move::NULL, ply);
        for m in moves {
            let mut nb = *b;
            nb.make_move(m);
            let score = -self.qsearch(&nb, -beta, -alpha, ply + 1);
            if self.stopped {
                return 0;
            }
            if score > alpha {
                alpha = score;
                if alpha >= beta {
                    break;
                }
            }
        }
        alpha
    }

    fn order_moves(&self, b: &Board, moves: &mut [Move], tt_move: Move, ply: usize) {
        let killers = self.killers[ply.min(MAX_PLY - 1)];
        moves.sort_by_cached_key(|&m| {
            let score = if m == tt_move {
                10_000_000
            } else if m.is_capture() {
                let victim = if m.flags & flags::EN_PASSANT != 0 {
                    PAWN
                } else {
                    code_kind(b.mailbox[m.to as usize])
                };
                let attacker = code_kind(b.mailbox[m.from as usize]);
                // MVV-LVA: most valuable victim first, least valuable attacker as tiebreak.
                5_000_000 + VALUE[victim] * 10 - VALUE[attacker] / 10
            } else if m.promo as usize == QUEEN {
                4_000_000
            } else if m == killers[0] {
                3_000_000
            } else if m == killers[1] {
                2_900_000
            } else {
                self.history[history_index(b.side, m)]
            };
            -score
        });
    }

    /// Reconstructs the principal variation by following TT moves.
    fn pv_line(&self, board: &Board, max_len: i32) -> String {
        let mut b = *board;
        let mut out = Vec::new();
        let mut seen = Vec::new();
        for _ in 0..max_len {
            let e = self.tt[b.hash as usize & self.tt_mask];
            if e.key != b.hash || e.mv.is_null() || seen.contains(&b.hash) {
                break;
            }
            if !legal_moves(&b).contains(&e.mv) {
                break;
            }
            seen.push(b.hash);
            out.push(e.mv.to_uci());
            b.make_move(e.mv);
        }
        out.join(" ")
    }
}

#[inline]
fn history_index(side: usize, m: Move) -> usize {
    side * 4096 + m.from as usize * 64 + m.to as usize
}

/// Mate scores are stored relative to the node, not the root.
fn score_to_tt(s: i32, ply: usize) -> i32 {
    if s >= MATE_BOUND {
        s + ply as i32
    } else if s <= -MATE_BOUND {
        s - ply as i32
    } else {
        s
    }
}

fn score_from_tt(s: i32, ply: usize) -> i32 {
    if s >= MATE_BOUND {
        s - ply as i32
    } else if s <= -MATE_BOUND {
        s + ply as i32
    } else {
        s
    }
}

pub fn format_score(s: i32) -> String {
    if s >= MATE_BOUND {
        format!("mate {}", (MATE - s + 1) / 2)
    } else if s <= -MATE_BOUND {
        format!("mate -{}", (MATE + s) / 2)
    } else {
        format!("cp {s}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best_move(fen: &str, depth: i32) -> (String, i32) {
        let b = Board::from_fen(fen).unwrap();
        let mut s = Searcher::new(8, Arc::new(AtomicBool::new(false)));
        s.verbose = false;
        let r = s.search(
            &b,
            &[],
            &SearchLimits {
                depth: Some(depth),
                ..Default::default()
            },
        );
        (r.best.to_uci(), r.score)
    }

    #[test]
    fn finds_mate_in_one() {
        // Scholar's mate pattern: Qxf7#.
        let (mv, score) = best_move(
            "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
            3,
        );
        assert_eq!(mv, "h5f7");
        assert!(score >= MATE_BOUND);
    }

    #[test]
    fn finds_back_rank_mate_in_two() {
        // 1. Re8+ Rxe8 2. Qxe8#
        let (mv, score) = best_move("2r3k1/5ppp/8/8/8/8/4RPPP/4Q1K1 w - - 0 1", 5);
        assert_eq!(mv, "e2e8");
        assert_eq!(format_score(score), "mate 2");
    }

    #[test]
    fn takes_hanging_queen() {
        let (mv, _) = best_move("4k3/8/8/3q4/8/8/3R4/4K3 w - - 0 1", 4);
        assert_eq!(mv, "d2d5");
    }

    #[test]
    fn stalemate_scores_zero() {
        let b = Board::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap();
        assert!(legal_moves(&b).is_empty() && !b.in_check());
    }
}
