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
- [x] Setup guide ([LICHESS_BOT.md](LICHESS_BOT.md)), systemd unit, `gummy rating` tracker
- [ ] Create the bot account and play the first rated games
- [ ] Run 24/7 on a small VPS or Raspberry Pi
- [ ] Chart the bot's rating over time in the README

## Milestone 4: Game import ✅
- [x] Chess.com and Lichess importer, incremental and deduplicated
- [ ] Clock times per move (Lichess `%clk` comments) for a "time pressure" feature

## Milestone 5: Play like me
- [x] Baseline: predict my move with a frequency table keyed by position (an opening-book model)
- [x] Evaluation on a time-based split: coverage plus top-1/top-3 accuracy by game phase, and Toast agreement
- [x] `toast-me` UCI engine: my moves when known, Toast otherwise, with a mate-in-one guard
- [ ] Weight recent games more, since my repertoire changes over time
- [ ] Pretrain a small policy network (board planes in, move probabilities out) on Lichess open-database games at my rating band
- [ ] Fine-tune on `positions.jsonl` from my own games
- [ ] Beat the baseline's overall top-1 with the network on the same `gummy evaluate` split
- [ ] Plug the network into `toast-me` for positions the lookup table hasn't seen
- [ ] Deploy as a second Lichess bot so friends can play my digital twin

## Evaluation
- [ ] Tapered PeSTO tables
- [ ] Pawn structure (passed, doubled, isolated), king safety, mobility
- [ ] Tune with Texel tuning on self-play positions
- [ ] NNUE (stretch goal)
