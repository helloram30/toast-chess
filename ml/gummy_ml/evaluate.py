"""Measures how well a model predicts your real moves.

The split is by *time*: train on your older games, test on your newest ones.
A random split would leak the future (a position from next week's game
"teaching" the model about last week's), and inflate the score.
"""

from __future__ import annotations

from collections import defaultdict
from dataclasses import dataclass, field

import chess
import chess.engine

from .model import FrequencyModel, position_key

PHASES = [("opening (ply < 20)", 0, 20), ("middlegame (20-59)", 20, 60), ("endgame (60+)", 60, 10_000)]


@dataclass
class Bucket:
    n: int = 0
    covered: int = 0
    top1: int = 0
    top3: int = 0

    def add(self, covered: bool, hit1: bool, hit3: bool) -> None:
        self.n += 1
        self.covered += covered
        self.top1 += hit1
        self.top3 += hit3

    def row(self) -> dict:
        pct = lambda a, b: round(100 * a / b, 1) if b else None  # noqa: E731
        return {
            "positions": self.n,
            "coverage_pct": pct(self.covered, self.n),
            "top1_when_known_pct": pct(self.top1, self.covered),
            "top3_when_known_pct": pct(self.top3, self.covered),
            "top1_overall_pct": pct(self.top1, self.n),
        }


@dataclass
class Report:
    train_games: int
    test_games: int
    model_positions: int
    overall: dict
    by_phase: dict = field(default_factory=dict)
    engine_agreement_pct: float | None = None
    engine_sample: int = 0


def time_split(examples: list[dict], test_frac: float) -> tuple[list[dict], list[dict]]:
    """Examples must already be ordered by time (positions.iter_examples does this)."""
    game_order = list(dict.fromkeys(ex["game_id"] for ex in examples))
    n_test = max(1, int(len(game_order) * test_frac)) if len(game_order) > 1 else 0
    test_ids = set(game_order[len(game_order) - n_test :])
    train = [ex for ex in examples if ex["game_id"] not in test_ids]
    test = [ex for ex in examples if ex["game_id"] in test_ids]
    return train, test


def evaluate(
    examples: list[dict],
    test_frac: float = 0.2,
    engine_path: str | None = None,
    engine_sample: int = 200,
    movetime_ms: int = 50,
) -> Report:
    train, test = time_split(examples, test_frac)
    model = FrequencyModel().fit(train)

    overall = Bucket()
    phases = defaultdict(Bucket)
    for ex in test:
        preds = model.predict(ex["fen"], k=3)
        covered = bool(preds)
        hit1 = covered and preds[0] == ex["move"]
        hit3 = covered and ex["move"] in preds
        overall.add(covered, hit1, hit3)
        for name, lo, hi in PHASES:
            if lo <= ex["ply"] < hi:
                phases[name].add(covered, hit1, hit3)

    report = Report(
        train_games=len({e["game_id"] for e in train}),
        test_games=len({e["game_id"] for e in test}),
        model_positions=len(model),
        overall=overall.row(),
        by_phase={name: phases[name].row() for name, _, _ in PHASES if phases[name].n},
    )

    if engine_path and test:
        # How often does the engine pick the move you actually played?
        # A rough "how engine-like is your play" number, and a second baseline.
        step = max(1, len(test) // engine_sample)
        sample = test[::step][:engine_sample]
        agree = 0
        with chess.engine.SimpleEngine.popen_uci(engine_path) as engine:
            for ex in sample:
                result = engine.play(chess.Board(ex["fen"]), chess.engine.Limit(time=movetime_ms / 1000))
                agree += result.move is not None and result.move.uci() == ex["move"]
        report.engine_sample = len(sample)
        report.engine_agreement_pct = round(100 * agree / len(sample), 1)
    return report


def format_report(r: Report) -> str:
    lines = [
        f"Trained on {r.train_games} older games ({r.model_positions} distinct positions); "
        f"tested on your {r.test_games} newest games.",
        "",
        f"{'':<22}{'positions':>10}{'known':>8}{'top-1*':>8}{'top-3*':>8}{'top-1':>8}",
    ]

    def fmt(name: str, row: dict) -> str:
        f = lambda v: "-" if v is None else f"{v}%"  # noqa: E731
        return (
            f"{name:<22}{row['positions']:>10}{f(row['coverage_pct']):>8}"
            f"{f(row['top1_when_known_pct']):>8}{f(row['top3_when_known_pct']):>8}{f(row['top1_overall_pct']):>8}"
        )

    lines.append(fmt("all", r.overall))
    for name, row in r.by_phase.items():
        lines.append(fmt(name, row))
    lines += [
        "",
        "known  = test positions you'd already reached in training games",
        "top-1* = model's first guess was your move, among known positions",
        "top-1  = same, over all positions (unknown counts as a miss)",
    ]
    if r.engine_agreement_pct is not None:
        lines.append(
            f"\nToast played your move in {r.engine_agreement_pct}% of {r.engine_sample} sampled test positions."
        )
    return "\n".join(lines)


__all__ = ["evaluate", "format_report", "time_split", "position_key"]
