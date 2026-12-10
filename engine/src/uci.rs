//! Universal Chess Interface (UCI) protocol loop.
//!
//! The search runs on its own thread so the engine can still answer
//! `isready` and `stop` while thinking. The `Searcher` (and its
//! transposition table) is moved into the thread and handed back when the
//! search finishes, so no locking is needed.

use crate::board::Board;
use crate::movegen::parse_uci_move;
use crate::perft::divide;
use crate::search::{SearchLimits, Searcher};
use std::io::{self, BufRead};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

const DEFAULT_HASH_MB: usize = 64;

struct Engine {
    board: Board,
    /// Hashes of all positions before `board`, for repetition detection.
    history: Vec<u64>,
    stop: Arc<AtomicBool>,
    searcher: Option<Box<Searcher>>,
    worker: Option<JoinHandle<Box<Searcher>>>,
}

impl Engine {
    fn new() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        Engine {
            board: Board::startpos(),
            history: Vec::new(),
            searcher: Some(Box::new(Searcher::new(DEFAULT_HASH_MB, stop.clone()))),
            stop,
            worker: None,
        }
    }

    /// Waits for a running search to finish and takes the searcher back.
    fn join(&mut self) {
        if let Some(handle) = self.worker.take() {
            self.searcher = Some(handle.join().expect("search thread panicked"));
        }
    }

    fn stop_search(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.join();
    }

    fn position(&mut self, tokens: &[&str]) {
        let moves_at = tokens.iter().position(|&t| t == "moves");
        let setup = &tokens[..moves_at.unwrap_or(tokens.len())];
        let board = match setup.first() {
            Some(&"startpos") => Board::startpos(),
            Some(&"fen") => match Board::from_fen(&setup[1..].join(" ")) {
                Ok(b) => b,
                Err(e) => {
                    println!("info string invalid fen: {e}");
                    return;
                }
            },
            _ => return,
        };
        self.board = board;
        self.history.clear();
        if let Some(i) = moves_at {
            for mv in &tokens[i + 1..] {
                match parse_uci_move(&self.board, mv) {
                    Some(m) => {
                        self.history.push(self.board.hash);
                        self.board.make_move(m);
                    }
                    None => {
                        println!("info string illegal move {mv}");
                        return;
                    }
                }
            }
        }
    }

    fn go(&mut self, tokens: &[&str]) {
        let mut limits = SearchLimits::default();
        let mut i = 0;
        while i < tokens.len() {
            let val = tokens.get(i + 1).and_then(|s| s.parse::<i64>().ok());
            let val_u = val.map(|v| v.max(0) as u64);
            match tokens[i] {
                "infinite" => limits.infinite = true,
                "depth" => limits.depth = val.map(|v| v as i32),
                "movetime" => limits.movetime = val_u,
                "wtime" => limits.wtime = val_u,
                "btime" => limits.btime = val_u,
                "winc" => limits.winc = val_u,
                "binc" => limits.binc = val_u,
                "movestogo" => limits.movestogo = val_u,
                "nodes" => limits.nodes = val_u,
                "perft" => {
                    self.perft(val.unwrap_or(1) as u32);
                    return;
                }
                _ => {}
            }
            i += 1;
        }
        self.stop.store(false, Ordering::Relaxed);
        let mut searcher = self.searcher.take().expect("searcher available");
        let board = self.board;
        let history = self.history.clone();
        self.worker = Some(std::thread::spawn(move || {
            let result = searcher.search(&board, &history, &limits);
            println!("bestmove {}", result.best.to_uci());
            searcher
        }));
    }

    fn perft(&self, depth: u32) {
        let start = Instant::now();
        let mut total = 0;
        for (mv, n) in divide(&self.board, depth) {
            println!("{mv}: {n}");
            total += n;
        }
        let ms = start.elapsed().as_millis().max(1) as u64;
        println!("\nNodes searched: {total}  ({} knps)", total / ms);
    }

    fn set_option(&mut self, tokens: &[&str]) {
        // setoption name Hash value 128
        let name = tokens.iter().position(|&t| t == "name");
        let value = tokens.iter().position(|&t| t == "value");
        if let (Some(n), Some(v)) = (name, value) {
            let opt = tokens[n + 1..v].join(" ");
            let val = tokens[v + 1..].join(" ");
            if opt.eq_ignore_ascii_case("hash") {
                if let (Ok(mb), Some(s)) = (val.parse::<usize>(), self.searcher.as_mut()) {
                    s.resize_tt(mb.clamp(1, 4096));
                }
            }
        }
    }
}

pub fn run() {
    let mut engine = Engine::new();
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(&cmd) = tokens.first() else { continue };
        match cmd {
            "uci" => {
                println!("id name Toast {}", env!("CARGO_PKG_VERSION"));
                println!("id author gummybearsontoast");
                println!("option name Hash type spin default {DEFAULT_HASH_MB} min 1 max 4096");
                println!("uciok");
            }
            "isready" => println!("readyok"),
            "ucinewgame" => {
                engine.stop_search();
                if let Some(s) = engine.searcher.as_mut() {
                    s.clear();
                }
                engine.board = Board::startpos();
                engine.history.clear();
            }
            "setoption" => {
                engine.join();
                engine.set_option(&tokens[1..]);
            }
            "position" => {
                engine.join();
                engine.position(&tokens[1..]);
            }
            "go" => {
                engine.join();
                engine.go(&tokens[1..]);
            }
            "stop" => engine.stop_search(),
            "d" => print!("{}", engine.board.pretty()),
            "quit" => {
                engine.stop_search();
                break;
            }
            _ => println!("info string unknown command: {line}"),
        }
    }
    engine.stop_search();
}
