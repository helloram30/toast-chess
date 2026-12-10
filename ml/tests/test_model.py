"""Tests for the play-like-me model, its evaluation, and the rating command."""

from __future__ import annotations

import random

import chess
import chess.pgn
import pytest

from gummy_ml import db, positions
from gummy_ml.evaluate import evaluate, format_report, time_split
from gummy_ml.model import FrequencyModel, position_key
from gummy_ml.rating import fetch_history, format_history

USER = "gummybearsontoast"


def make_pgn(moves: list[str], white: str, black: str, day: int, game_no: int, result="*") -> str:
    game = chess.pgn.Game()
    game.headers.update(
        {
            "White": white,
            "Black": black,
            "Result": result,
            "UTCDate": f"2026.01.{day:02d}",
            "UTCTime": "12:00:00",
            "Site": f"https://lichess.org/g{game_no:07d}",
        }
    )
    node = game
    board = chess.Board()
    for san in moves:
        move = board.parse_san(san)
        node = node.add_variation(move)
        board.push(move)
    return str(game) + "\n\n"


@pytest.fixture
def repertoire_db(tmp_path):
    """20 games where White (the user) always opens 1.e4 2.Nf3 and Black varies;
    then 1-4 random moves so later positions are mostly unique."""
    rng = random.Random(7)
    pgns = []
    for i in range(20):
        black_reply = ["e5", "c5", "e6", "c6"][i % 4]
        moves = ["e4", black_reply, "Nf3"]
        board = chess.Board()
        for san in moves:
            board.push_san(san)
        for _ in range(rng.randint(1, 4)):
            move = rng.choice(list(board.legal_moves))
            moves.append(board.san(move))
            board.push(move)
        pgns.append(make_pgn(moves, USER, f"opp{i}", day=i + 1, game_no=i))
    conn = db.connect(tmp_path / "games.sqlite")
    db.insert_games(conn, db.parse_pgn_stream("".join(pgns), "lichess", USER))
    return conn


def test_position_key_ignores_move_counters_and_illegal_ep():
    a = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1"
    b = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 5 40"
    assert position_key(a) == position_key(b)


def test_position_key_merges_transpositions():
    b1, b2 = chess.Board(), chess.Board()
    for m in ["e4", "e5", "Nf3", "Nc6"]:
        b1.push_san(m)
    for m in ["Nf3", "Nc6", "e4", "e5"]:
        b2.push_san(m)
    assert position_key(b1.fen()) == position_key(b2.fen())


def test_model_ranks_and_samples_by_frequency(tmp_path):
    start = chess.STARTING_FEN
    examples = [{"fen": start, "move": "e2e4", "game_id": f"g{i}"} for i in range(5)]
    examples += [{"fen": start, "move": "d2d4", "game_id": "g9"}]
    m = FrequencyModel().fit(examples)
    assert m.moves(start) == [("e2e4", 5), ("d2d4", 1)]
    assert m.predict(start, k=2) == ["e2e4", "d2d4"]
    assert m.sample(start, temperature=0) == "e2e4"
    assert m.sample(start, min_count=6) is None
    assert m.predict("8/8/8/8/8/8/8/K6k w - - 0 1") == []

    rng = random.Random(0)
    picks = [m.sample(start, rng=rng) for _ in range(600)]
    assert 0.75 < picks.count("e2e4") / 600 < 0.92  # ~5/6

    path = tmp_path / "model.json"
    m.save(path)
    loaded = FrequencyModel.load(path)
    assert loaded.moves(start) == m.moves(start) and loaded.games == 6


def test_time_split_holds_out_newest_games(repertoire_db):
    examples = list(positions.iter_examples(repertoire_db))
    train, test = time_split(examples, 0.2)
    train_ids = {e["game_id"] for e in train}
    test_ids = {e["game_id"] for e in test}
    assert len(test_ids) == 4 and not train_ids & test_ids
    newest_train = max(e["game_id"] for e in train)
    assert all(t > newest_train for t in test_ids)  # ids increase with date in this fixture


def test_evaluate_learns_the_repertoire(repertoire_db):
    report = evaluate(list(positions.iter_examples(repertoire_db)), test_frac=0.2)
    opening = report.by_phase["opening (ply < 20)"]
    # Move 1 (e4) and move 2 (Nf3 after each known reply) are always known and right.
    assert report.train_games == 16 and report.test_games == 4
    assert opening["top1_when_known_pct"] == 100.0
    assert 0 < opening["coverage_pct"] < 100  # random later moves are unseen
    assert "tested on your 4 newest games" in format_report(report)


def test_variant_games_are_excluded_from_training(tmp_path):
    """Regression: a crazyhouse game's FEN has a pocket ('...RNBQKBNR[]') that
    crashed `gummy train`. Variants are skipped; From Position games are kept."""
    from pathlib import Path

    conn = db.connect(tmp_path / "games.sqlite")
    text = (Path(__file__).parent / "fixtures" / "variants.pgn").read_text()
    assert db.insert_games(conn, db.parse_pgn_stream(text, "lichess", USER)) == 3

    examples = list(positions.iter_examples(conn))
    assert {e["game_id"] for e in examples} == {"lichess:FromPos1"}
    assert [e["move"] for e in examples] == ["e2e4", "e1d2"]
    model = FrequencyModel().fit(examples)  # must not raise
    assert len(model) == 2


class FakeResp:
    status_code = 200

    def __init__(self, payload):
        self._payload = payload

    def json(self):
        return self._payload


def test_rating_history_parses_zero_based_months():
    payload = [
        {"name": "Blitz", "points": [[2026, 10, 1, 1500], [2026, 11, 9, 1720], [2026, 11, 10, 1690]]},
        {"name": "Bullet", "points": []},
    ]
    hist = fetch_history("ToastBot", get=lambda url, **kw: FakeResp(payload))
    assert list(hist) == ["Blitz"]
    assert str(hist["Blitz"][0][0]) == "2026-11-01"
    text = format_history("ToastBot", hist)
    assert "1500" in text and "1720" in text and "+190" in text
