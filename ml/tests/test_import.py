"""Offline tests: HTTP is replaced by a fake that serves fixture PGNs.
The fixture games are made up; they are not real games from either site."""

from __future__ import annotations

import json
from datetime import datetime, timezone
from pathlib import Path

import pytest

from gummy_ml import db, positions, sources

FIXTURES = Path(__file__).parent / "fixtures"
USER = "gummybearsontoast"


class FakeResponse:
    def __init__(self, status_code=200, text="", payload=None):
        self.status_code = status_code
        self.text = text
        self._payload = payload

    def json(self):
        return self._payload


class FakeHttp:
    """Records every request and answers from a url -> response map."""

    def __init__(self, routes):
        self.routes = routes
        self.calls = []

    def __call__(self, url, headers=None, params=None):
        self.calls.append((url, params))
        return self.routes.get(url, FakeResponse(404))


@pytest.fixture
def conn(tmp_path):
    return db.connect(tmp_path / "games.sqlite")


def chesscom_routes():
    base = f"https://api.chess.com/pub/player/{USER}/games"
    this_month = datetime.now(timezone.utc).strftime("%Y/%m")
    return {
        f"{base}/archives": FakeResponse(
            payload={"archives": [f"{base}/2025/01", f"{base}/{this_month}"]}
        ),
        f"{base}/2025/01/pgn": FakeResponse(text=(FIXTURES / "chesscom_2025_01.pgn").read_text()),
        f"{base}/{this_month}/pgn": FakeResponse(text=""),
    }


def lichess_route():
    return {
        f"https://lichess.org/api/games/user/{USER}": FakeResponse(
            text=(FIXTURES / "lichess.pgn").read_text()
        )
    }


def test_chesscom_import_parses_and_identifies_user(conn):
    added = sources.sync_chesscom(conn, USER, get=FakeHttp(chesscom_routes()), log=lambda *_: None)
    assert added == 2
    rows = {r["id"]: r for r in conn.execute("SELECT * FROM games")}
    g1 = rows["chesscom:100000000001"]
    assert g1["user_color"] == "white" and g1["result"] == "1-0" and g1["white_elo"] == 1210
    assert g1["played_at"].startswith("2025-01-05T18:22:01")
    assert rows["chesscom:100000000002"]["user_color"] == "black"


def test_chesscom_skips_finished_months_on_resync(conn):
    http = FakeHttp(chesscom_routes())
    sources.sync_chesscom(conn, USER, get=http, log=lambda *_: None)
    http.calls.clear()
    added = sources.sync_chesscom(conn, USER, get=http, log=lambda *_: None)
    fetched = [url for url, _ in http.calls]
    assert added == 0
    assert not any("2025/01/pgn" in u for u in fetched), "finished month was re-downloaded"
    assert any(u.endswith("/pgn") for u in fetched), "current month should be re-checked"


def test_lichess_import_is_case_insensitive_and_incremental(conn):
    http = FakeHttp(lichess_route())
    added = sources.sync_lichess(conn, USER, get=http, log=lambda *_: None)
    assert added == 2
    colors = dict(conn.execute("SELECT id, user_color FROM games").fetchall())
    assert colors == {"lichess:AbCdEfGh": "white", "lichess:IjKlMnOp": "black"}

    # Second sync asks only for games after the newest stored one, and dedupes.
    added_again = sources.sync_lichess(conn, USER, get=http, log=lambda *_: None)
    assert added_again == 0
    _, params = http.calls[-1]
    expected_ms = int(datetime(2026, 11, 25, 2, 45, tzinfo=timezone.utc).timestamp() * 1000) + 1
    assert params["since"] == str(expected_ms)


def test_unknown_user_is_handled(conn):
    assert sources.sync_lichess(conn, "nobody", get=FakeHttp({}), log=lambda *_: None) == 0


def test_export_positions_only_includes_user_moves(conn, tmp_path):
    sources.sync_chesscom(conn, USER, get=FakeHttp(chesscom_routes()), log=lambda *_: None)
    sources.sync_lichess(conn, USER, get=FakeHttp(lichess_route()), log=lambda *_: None)
    out = tmp_path / "positions.jsonl"
    n = positions.export_jsonl(conn, out)
    examples = [json.loads(line) for line in out.read_text().splitlines()]
    assert n == len(examples)

    # Scholar's mate as White: e4, Bc4, Qh5, Qxf7# -> 4 of the user's moves.
    scholars = [e for e in examples if e["game_id"] == "chesscom:100000000001"]
    assert [e["move"] for e in scholars] == ["e2e4", "f1c4", "d1h5", "h5f7"]
    assert scholars[0]["fen"].startswith("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w")

    # Fool's mate as Black: e5, Qh4# -> 2 moves, all with Black to move.
    fools = [e for e in examples if e["game_id"] == "chesscom:100000000002"]
    assert [e["move"] for e in fools] == ["e7e5", "d8h4"]
    assert all(" b " in e["fen"] for e in fools)

    # Every exported move is legal in its position.
    import chess

    for e in examples:
        assert chess.Move.from_uci(e["move"]) in chess.Board(e["fen"]).legal_moves

    # Lichess: 4 moves as White in the Russian Game, 2 as Black in the Scandinavian.
    assert n == 4 + 2 + 4 + 2
