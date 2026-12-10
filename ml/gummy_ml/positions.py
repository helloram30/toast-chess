"""Turns your games into (position -> the move you played) training examples.

This is the dataset for the "play like me" model: given a FEN, predict the
move gummybearsontoast actually chose. Only positions where you were to move
are exported.
"""

from __future__ import annotations

import io
import json
import sqlite3
from collections.abc import Iterator
from pathlib import Path

import chess.pgn


# Lichess writes "From Position" for normal-rules games from a custom start.
STANDARD_VARIANTS = {"", "standard", "chess", "from position"}


def is_standard_chess(game: chess.pgn.Game) -> bool:
    """False for crazyhouse, Chess960, atomic, etc. Their positions and moves
    aren't normal chess, so they'd corrupt a model of your standard play."""
    variant = game.headers.get("Variant", "").strip().lower()
    return variant in STANDARD_VARIANTS and type(game.board()) is chess.Board


def iter_examples(conn: sqlite3.Connection, min_ply: int = 0) -> Iterator[dict]:
    rows = conn.execute(
        "SELECT id, source, played_at, white_elo, black_elo, time_control, result, user_color, pgn "
        "FROM games WHERE user_color IS NOT NULL ORDER BY played_at"
    )
    for row in rows:
        game = chess.pgn.read_game(io.StringIO(row["pgn"]))
        if game is None or not is_standard_chess(game):
            continue
        user_is_white = row["user_color"] == "white"
        user_elo = row["white_elo"] if user_is_white else row["black_elo"]
        opp_elo = row["black_elo"] if user_is_white else row["white_elo"]
        board = game.board()
        for ply, move in enumerate(game.mainline_moves()):
            if board.turn == (chess.WHITE if user_is_white else chess.BLACK) and ply >= min_ply:
                yield {
                    "game_id": row["id"],
                    "source": row["source"],
                    "ply": ply,
                    "fen": board.fen(),
                    "move": move.uci(),
                    "user_elo": user_elo,
                    "opp_elo": opp_elo,
                    "time_control": row["time_control"],
                    "result": row["result"],
                    "user_color": row["user_color"],
                }
            board.push(move)


def export_jsonl(conn: sqlite3.Connection, out_path: str | Path, min_ply: int = 0) -> int:
    count = 0
    with open(out_path, "w", encoding="utf-8") as f:
        for example in iter_examples(conn, min_ply=min_ply):
            f.write(json.dumps(example) + "\n")
            count += 1
    return count
