"""End-to-end tests for the toast-me engine. Needs the Toast binary
(`cargo build --release` in engine/); skipped if it isn't built."""

from __future__ import annotations

import threading
import time

import chess
import pytest

from gummy_ml.model import FrequencyModel
from gummy_ml.uci_me import DEFAULT_ENGINE, ToastMe, allows_mate_in_one

pytestmark = pytest.mark.skipif(not DEFAULT_ENGINE.exists(), reason="Toast binary not built")


class Output:
    """Thread-safe stdout stand-in that can wait for a line."""

    def __init__(self):
        self.lines: list[str] = []
        self.cond = threading.Condition()

    def write(self, s: str) -> None:
        with self.cond:
            self.lines.extend(line for line in s.splitlines() if line)
            self.cond.notify_all()

    def flush(self) -> None:
        pass

    def wait_for(self, prefix: str, timeout: float = 10.0) -> str:
        deadline = time.time() + timeout
        with self.cond:
            while True:
                for line in self.lines:
                    if line.startswith(prefix):
                        self.lines.remove(line)
                        return line
                remaining = deadline - time.time()
                if remaining <= 0:
                    raise AssertionError(f"timed out waiting for {prefix!r}; got {self.lines}")
                self.cond.wait(remaining)


def model_file(tmp_path, entries):
    examples = [{"fen": fen, "move": mv, "game_id": f"g{i}"} for i, (fen, mv) in enumerate(entries)]
    path = tmp_path / "model.json"
    FrequencyModel().fit(examples).save(path)
    return str(path)


@pytest.fixture
def engine_factory():
    engines = []

    def make(model_path, **kw):
        out = Output()
        e = ToastMe(str(DEFAULT_ENGINE), model_path, out=out, seed=1)
        for k, v in kw.items():
            setattr(e, k, v)
        engines.append(e)
        return e, out

    yield make
    for e in engines:
        e.close()


def test_handshake_and_isready(engine_factory, tmp_path):
    e, out = engine_factory(str(tmp_path / "missing.json"))
    e.handle("uci")
    assert out.wait_for("id name") == "id name Toast-Me"
    assert "playing as plain Toast" in out.wait_for("info string")
    out.wait_for("uciok")
    e.handle("isready")
    out.wait_for("readyok")


def test_plays_your_move_in_a_known_position(engine_factory, tmp_path):
    # You always answer 1.e4 with the Scandinavian (1...d5).
    after_e4 = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"
    e, out = engine_factory(model_file(tmp_path, [(after_e4, "d7d5")] * 3))
    e.handle("position startpos moves e2e4")
    e.handle("go wtime 60000 btime 60000")
    assert "played 3x" in out.wait_for("info string your move")
    assert out.wait_for("bestmove") == "bestmove d7d5"


def test_falls_back_to_toast_in_unknown_positions(engine_factory, tmp_path):
    e, out = engine_factory(model_file(tmp_path, [(chess.STARTING_FEN, "e2e4")] * 3))
    e.handle("position startpos moves d2d4 d7d5")
    e.handle("go depth 3")
    best = out.wait_for("bestmove").split()[1]
    board = chess.Board()
    board.push_uci("d2d4")
    board.push_uci("d7d5")
    assert chess.Move.from_uci(best) in board.legal_moves
    assert out.wait_for("info depth 3")  # Toast's own search output was relayed


def test_min_count_threshold(engine_factory, tmp_path):
    e, out = engine_factory(model_file(tmp_path, [(chess.STARTING_FEN, "a2a3")]))  # played only once
    e.handle("position startpos")
    e.handle("go depth 2")
    assert out.wait_for("bestmove") != "bestmove a2a3"  # MinCount defaults to 2
    e.handle("setoption name MinCount value 1")
    e.handle("go depth 2")
    assert out.wait_for("bestmove") == "bestmove a2a3"


def test_skips_your_move_if_it_allows_mate_in_one(engine_factory, tmp_path):
    # Fool's mate setup: after 1.f3 e5, your habit 2.g4?? allows Qh4#.
    fen = "rnbqkbnr/pppp1ppp/8/4p3/8/5P2/PPPPP1PP/RNBQKBNR w KQkq - 0 2"
    board = chess.Board(fen)
    assert allows_mate_in_one(board, chess.Move.from_uci("g2g4"))
    e, out = engine_factory(model_file(tmp_path, [(fen, "g2g4")] * 5))
    e.handle(f"position fen {fen}")
    e.handle("go depth 3")
    assert out.wait_for("bestmove") != "bestmove g2g4"


def test_max_depth_caps_toast(engine_factory, tmp_path):
    e, out = engine_factory(str(tmp_path / "missing.json"))
    e.handle("setoption name MaxDepth value 2")
    e.handle("position startpos")
    e.handle("go infinite")
    out.wait_for("bestmove", timeout=5)  # would never finish without the cap
    assert not any(line.startswith("info depth 3") for line in out.lines)
