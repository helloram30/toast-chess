# 🍞 Toast Chess

A chess engine written from scratch in Rust, plus a Python pipeline that learns to **play like me** from my own games on Chess.com and Lichess.

| Part | Language | What it does |
|---|---|---|
| [`engine/`](engine) | Rust | **Toast**, a UCI chess engine: bitboard move generation, alpha-beta search, transposition table |
| [`ml/`](ml) | Python | Imports my games from both sites into SQLite and exports (position → my move) training data |
| [`tools/`](tools) | Python | Self-play harness that referees the engine with python-chess |

## Status

- ✅ Legal move generation, verified with the standard perft suite (6 positions, up to 4.8M nodes each)
- ✅ Search: iterative deepening, alpha-beta, quiescence, transposition table, killer/history move ordering, check extensions
- ✅ UCI protocol with a background search thread (`stop` and `isready` respond mid-search)
- ✅ Incremental importer for Chess.com and Lichess, deduplicated by game ID
- ⬜ Lichess bot running 24/7
- ⬜ "Play like me" model

See [docs/ROADMAP.md](docs/ROADMAP.md) for what's next.

## Quick start

### Engine

```bash
cd engine
cargo build --release
cargo test --release            # unit tests + perft suite
./target/release/toast bench    # fixed-depth search benchmark
./target/release/toast perft 5  # move generator speed/correctness
./target/release/toast          # UCI mode: load it into any chess GUI
```

To play against it, add `engine/target/release/toast` as a UCI engine in a GUI like [Cute Chess](https://cutechess.com/), Arena, or [En Croissant](https://encroissant.org/).

### My games

```bash
cd ml
python -m venv .venv && source .venv/bin/activate
pip install -e ".[dev]"

export GUMMY_CONTACT="you@example.com"   # Chess.com asks API clients for contact info
gummy import                    # fetch everything from both sites (re-run anytime; it's incremental)
gummy stats                     # results and most-played openings per site
gummy export-positions --out positions.jsonl --min-ply 8
```

Usernames default to `gummybearsontoast`. Override them with `--chesscom NAME` or `--lichess NAME`. Setting `LICHESS_TOKEN` to a personal API token raises Lichess's rate limit.

### Self-play check

```bash
python tools/selfplay.py --games 10 --movetime 50
```

## Design notes

**Board.** Twelve bitboards (one per piece type and color) for fast set operations, plus a 64-square mailbox for "what's on this square?" lookups. The `Board` is `Copy` (about 200 bytes), so search uses *copy-make*: it clones the board and applies the move, with no unmake logic to get wrong.

**Move generation.** Pseudo-legal generation, then a legality filter that makes each move and checks whether our king is attacked. Slider attacks use classical ray lookups with `lsb`/`msb` blocker detection. Correctness is proven by perft: counting every leaf node of the move tree and matching published counts for positions that stress castling, en passant, promotions, and pins. A separate test walks the tree and asserts the incremental Zobrist hash always equals a full recompute.

**Search.** Negamax alpha-beta inside iterative deepening. Quiescence search keeps resolving captures past the depth limit, so the engine never evaluates the middle of a trade. Moves are ordered by TT move, then captures (MVV-LVA), then killers, then history; good ordering is what makes alpha-beta fast. Mate scores are stored in the TT relative to the node, so they stay correct when found through transpositions.

**Threading.** The UCI loop moves the `Searcher` into a worker thread and gets it back on `join()`. The transposition table persists between moves with no `Mutex`.

**Importer.** Chess.com archives are monthly. Finished months never change, so each is downloaded once and recorded in a `sync_state` table. Lichess syncs with `since=<last game ms>`. Games are keyed by `<source>:<site id>`, so re-running is always safe. HTTP is injected, so the tests run offline against fixture PGNs.

## Putting Toast on Lichess

Bots need a **separate, new Lichess account**. Upgrading to a bot account only works on an account that hasn't played any games, and it **can't be undone**, so don't use your main account.

1. Create the bot account, then create an API token for it with the bot scope.
2. Clone [lichess-bot](https://github.com/lichess-bot-devs/lichess-bot) and follow its README to upgrade the account.
3. In its `config.yml`, set `engine.dir` to `engine/target/release` and `engine.name` to `toast`, with protocol `uci`.
4. Run it, and challenge your bot from your main account.
