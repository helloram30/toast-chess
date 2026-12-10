"""Plays the engine against itself through UCI, with python-chess as an
independent referee: any illegal move, crash, or protocol error fails loudly.

    python tools/selfplay.py --games 10 --movetime 50
"""

from __future__ import annotations

import argparse
import collections
import random
from pathlib import Path

import chess
import chess.engine

DEFAULT_ENGINE = Path(__file__).resolve().parents[1] / "engine/target/release/toast"
# A few varied openings so games aren't all identical.
OPENINGS = ["", "e2e4 c7c5", "d2d4 d7d5 c2c4", "e2e4 e7e5 g1f3 b8c6 f1b5", "c2c4 e7e5", "g1f3 g8f6 g2g3"]


def play(engine_path: str, movetime_ms: int, opening: str, max_plies: int = 300) -> chess.Board:
    board = chess.Board()
    for uci in opening.split():
        board.push_uci(uci)
    with chess.engine.SimpleEngine.popen_uci(engine_path) as engine:
        while not board.is_game_over(claim_draw=True) and board.ply() < max_plies:
            result = engine.play(board, chess.engine.Limit(time=movetime_ms / 1000))
            if result.move is None or result.move not in board.legal_moves:
                raise AssertionError(f"illegal move {result.move} in {board.fen()}")
            board.push(result.move)
    return board


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--engine", default=str(DEFAULT_ENGINE))
    p.add_argument("--games", type=int, default=6)
    p.add_argument("--movetime", type=int, default=30, help="ms per move")
    args = p.parse_args()

    results = collections.Counter()
    for i in range(args.games):
        opening = OPENINGS[i % len(OPENINGS)] if i < len(OPENINGS) else random.choice(OPENINGS)
        board = play(args.engine, args.movetime, opening)
        outcome = board.outcome(claim_draw=True)
        label = outcome.termination.name.lower() if outcome else "ply limit"
        results[outcome.result() if outcome else "*"] += 1
        print(f"game {i + 1}: {board.ply():>3} plies  {outcome.result() if outcome else '*':<7} {label}")
    print("results:", dict(results))


if __name__ == "__main__":
    main()
