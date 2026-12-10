# Roadmap

The baseline is deliberately simple so every improvement can be **measured**. The rule for engine work: no change lands without evidence. Run a match against the previous version (e.g. with [fastchess](https://github.com/Disservin/fastchess) or cutechess-cli using SPRT) and record the Elo change in the PR description. That record is the best part of this project to show in interviews.

## Milestone 1: Move generation ✅
- [x] Bitboards, FEN, make-move, Zobrist hashing
- [x] Perft suite in CI
- [ ] Magic bitboards for slider attacks (measure the perft speedup)
- [ ] Generate legal moves directly using pin and check masks, instead of make-and-test

## Milestone 2: Search ✅ (baseline)
- [x] Iterative deepening, alpha-beta, quiescence, TT, MVV-LVA, killers, history
- [ ] Principal variation search (PVS)
- [ ] Null-move pruning (needs `Board::make_null_move`)
- [ ] Late move reductions (LMR)
- [ ] Aspiration windows
- [ ] Static exchange evaluation (SEE) to prune losing captures in quiescence
- [ ] Insufficient-material draw detection
- [ ] Incremental move picking instead of sorting the whole list

## Milestone 3: Lichess bot
- [ ] Bot account and lichess-bot config (see README)
- [ ] Run 24/7 on a small VPS or Raspberry Pi with a systemd service
- [ ] Track the bot's rating over time and chart it in the README

## Milestone 4: Game import ✅
- [x] Chess.com and Lichess importer, incremental and deduplicated
- [ ] Clock times per move (Lichess `%clk` comments) for a "time pressure" feature

## Milestone 5: Play like me
- [ ] Baseline: predict my move with a frequency table keyed by position (an opening-book model)
- [ ] Pretrain a small policy network (board planes in, move probabilities out) on Lichess open-database games at my rating band
- [ ] Fine-tune on `positions.jsonl` from my own games
- [ ] Evaluation: top-1 and top-3 move-matching accuracy on a held-out set of my games, sorted by date so there's no leakage from the future
- [ ] Export to ONNX and load it in Rust, then add a UCI option `Style = Me` where the engine samples from my policy, filtered by a shallow search to avoid one-move blunders I wouldn't make
- [ ] Deploy as a second Lichess bot so friends can play my digital twin

## Evaluation
- [ ] Tapered PeSTO tables
- [ ] Pawn structure (passed, doubled, isolated), king safety, mobility
- [ ] Tune with Texel tuning on self-play positions
- [ ] NNUE (stretch goal)
