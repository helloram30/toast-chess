use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;
use toast::board::Board;
use toast::perft::perft;
use toast::search::{SearchLimits, Searcher};

/// Fixed positions for `toast bench`: a quick, repeatable speed and
/// node-count check. If a change alters the node count, it changed the search.
const BENCH_FENS: [&str; 4] = [
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "r1bq1rk1/pp2bppp/2n1pn2/3p4/2PP4/2N1PN2/PP3PPP/R2QKB1R w KQ - 0 8",
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("perft") => {
            let depth: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(5);
            let board = match args.get(3) {
                Some(_) => Board::from_fen(&args[3..].join(" ")).expect("valid FEN"),
                None => Board::startpos(),
            };
            let start = Instant::now();
            let nodes = perft(&board, depth);
            let ms = start.elapsed().as_millis().max(1);
            println!(
                "perft({depth}) = {nodes}  [{ms} ms, {} Mnps]",
                nodes as u128 / ms / 1000
            );
        }
        Some("bench") => {
            let depth: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(6);
            let mut total = 0;
            let start = Instant::now();
            for fen in BENCH_FENS {
                let mut s = Searcher::new(16, Arc::new(AtomicBool::new(false)));
                s.verbose = false;
                let b = Board::from_fen(fen).unwrap();
                let r = s.search(
                    &b,
                    &[],
                    &SearchLimits {
                        depth: Some(depth),
                        ..Default::default()
                    },
                );
                println!("{:>10} nodes  best {:<6} {}", r.nodes, r.best.to_uci(), fen);
                total += r.nodes;
            }
            let ms = start.elapsed().as_millis().max(1) as u64;
            println!("bench: {total} nodes  {} nps", total * 1000 / ms);
        }
        _ => toast::uci::run(),
    }
}
