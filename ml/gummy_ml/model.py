"""Baseline "play like me" model: a lookup table of the moves you've played
in each exact position you've reached, with how often you played them.

It can't generalize to positions you've never seen (that's what a neural
network is for, later), but it captures your opening repertoire exactly, and
it sets the accuracy number any fancier model has to beat.
"""

from __future__ import annotations

import json
import random
from collections import Counter, defaultdict
from collections.abc import Iterable
from pathlib import Path

import chess

FORMAT_VERSION = 1


def position_key(fen: str) -> str:
    """FEN without move counters, so the same position reached at a different
    move number (or by transposition) maps to the same key. En passant is
    included only when a capture is actually legal."""
    board = chess.Board(fen)
    return " ".join(board.fen(en_passant="legal").split()[:4])


class FrequencyModel:
    def __init__(self) -> None:
        self.table: dict[str, Counter[str]] = defaultdict(Counter)
        self.games = 0

    def fit(self, examples: Iterable[dict]) -> "FrequencyModel":
        games = set()
        for ex in examples:
            self.table[position_key(ex["fen"])][ex["move"]] += 1
            games.add(ex["game_id"])
        self.games += len(games)
        return self

    def __len__(self) -> int:
        return len(self.table)

    def moves(self, fen: str) -> list[tuple[str, int]]:
        """Your moves in this position, most played first (ties: alphabetical, for determinism)."""
        counts = self.table.get(position_key(fen))
        if not counts:
            return []
        return sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))

    def predict(self, fen: str, k: int = 1) -> list[str]:
        return [m for m, _ in self.moves(fen)[:k]]

    def sample(
        self,
        fen: str,
        min_count: int = 1,
        temperature: float = 1.0,
        rng: random.Random | None = None,
    ) -> str | None:
        """Picks one of your moves, weighted by how often you played it.
        temperature < 1 favors your main line; 0 always plays it."""
        moves = [(m, c) for m, c in self.moves(fen) if c >= min_count]
        if not moves:
            return None
        if temperature <= 0:
            return moves[0][0]
        rng = rng or random.Random()
        weights = [c ** (1.0 / temperature) for _, c in moves]
        return rng.choices([m for m, _ in moves], weights=weights, k=1)[0]

    def save(self, path: str | Path) -> None:
        data = {
            "format": FORMAT_VERSION,
            "kind": "frequency",
            "games": self.games,
            "positions": {k: dict(v) for k, v in self.table.items()},
        }
        Path(path).write_text(json.dumps(data, separators=(",", ":")))

    @classmethod
    def load(cls, path: str | Path) -> "FrequencyModel":
        data = json.loads(Path(path).read_text())
        if data.get("format") != FORMAT_VERSION:
            raise ValueError(f"unsupported model format in {path}")
        m = cls()
        m.games = data.get("games", 0)
        for key, moves in data["positions"].items():
            m.table[key] = Counter(moves)
        return m
