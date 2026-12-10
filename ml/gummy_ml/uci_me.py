"""toast-me: a UCI engine that plays like gummybearsontoast.

It sits between a chess GUI (or lichess-bot) and Toast:
- In a position you've reached before, it plays one of *your* moves there,
  weighted by how often you chose it.
- Anywhere else, it forwards the search to Toast.

A guard skips any of your moves that would allow mate in one, so the twin
copies your style without copying a one-move blunder.

UCI options (settable from a GUI or lichess-bot's uci_options):
  Model        path to model.json          (default: ml/model.json)
  MinCount     times you must have played a move for it to be used (default 2)
  Temperature  1 = your real frequencies, 0 = always your main line (default 1)
  MaxDepth     cap Toast's search depth to weaken it, 0 = no cap (default 0)
Any other option (e.g. Hash) is passed through to Toast.
"""

from __future__ import annotations

import argparse
import os
import random
import subprocess
import sys
import threading
from pathlib import Path
from typing import TextIO

import chess

from .model import FrequencyModel

REPO = Path(__file__).resolve().parents[2]
DEFAULT_ENGINE = REPO / "engine" / "target" / "release" / "toast"
DEFAULT_MODEL = REPO / "ml" / "model.json"


def allows_mate_in_one(board: chess.Board, move: chess.Move) -> bool:
    b = board.copy(stack=False)
    b.push(move)
    for reply in b.legal_moves:
        b.push(reply)
        mate = b.is_checkmate()
        b.pop()
        if mate:
            return True
    return False


def parse_position(tokens: list[str]) -> chess.Board | None:
    """tokens after 'position': startpos | fen <6 fields>, then optional 'moves ...'."""
    if not tokens:
        return None
    moves_at = tokens.index("moves") if "moves" in tokens else len(tokens)
    if tokens[0] == "startpos":
        board = chess.Board()
    elif tokens[0] == "fen":
        try:
            board = chess.Board(" ".join(tokens[1:moves_at]))
        except ValueError:
            return None
    else:
        return None
    for uci in tokens[moves_at + 1 :]:
        try:
            board.push_uci(uci)
        except ValueError:
            return None
    return board


class ToastMe:
    def __init__(self, engine_path: str, model_path: str | None, out: TextIO = sys.stdout, seed: int | None = None):
        self.out = out
        self.lock = threading.Lock()
        self.board = chess.Board()
        self.rng = random.Random(seed)
        self.min_count = 2
        self.temperature = 1.0
        self.max_depth = 0
        self.model: FrequencyModel | None = None
        self.model_note = ""
        self.load_model(model_path)

        self.proc = subprocess.Popen(
            [engine_path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1
        )
        # Handshake with Toast privately, then relay everything it says.
        self._send("uci")
        for line in self.proc.stdout:
            if line.strip() == "uciok":
                break
        self.relay = threading.Thread(target=self._relay, daemon=True)
        self.relay.start()

    def load_model(self, path: str | None) -> None:
        if path and Path(path).exists():
            self.model = FrequencyModel.load(path)
            self.model_note = f"loaded {path}: {len(self.model)} positions from {self.model.games} games"
        else:
            self.model = None
            self.model_note = f"no model at {path}; playing as plain Toast (run `gummy train`)"

    def _send(self, line: str) -> None:
        self.proc.stdin.write(line + "\n")
        self.proc.stdin.flush()

    def _emit(self, line: str) -> None:
        with self.lock:
            self.out.write(line + "\n")
            self.out.flush()

    def _relay(self) -> None:
        for line in self.proc.stdout:
            self._emit(line.rstrip("\n"))

    def book_move(self) -> tuple[chess.Move, int] | None:
        if self.model is None or self.board.is_game_over():
            return None
        candidates = dict(self.model.moves(self.board.fen()))
        choice = self.model.sample(self.board.fen(), self.min_count, self.temperature, self.rng)
        if choice is None:
            return None
        move = chess.Move.from_uci(choice)
        if move not in self.board.legal_moves or allows_mate_in_one(self.board, move):
            return None
        return move, candidates[choice]

    def set_option(self, tokens: list[str], raw: str) -> None:
        if "name" not in tokens:
            return
        n = tokens.index("name")
        v = tokens.index("value") if "value" in tokens else len(tokens)
        name = " ".join(tokens[n + 1 : v]).lower()
        value = " ".join(tokens[v + 1 :])
        try:
            if name == "model":
                self.load_model(value)
                self._emit(f"info string {self.model_note}")
            elif name == "mincount":
                self.min_count = max(1, int(value))
            elif name == "temperature":
                self.temperature = max(0.0, float(value))
            elif name == "maxdepth":
                self.max_depth = max(0, int(value))
            else:
                self._send(raw)
        except ValueError:
            self._emit(f"info string bad value for {name}: {value}")

    def handle(self, line: str) -> bool:
        """Processes one UCI command. Returns False on quit."""
        tokens = line.split()
        if not tokens:
            return True
        cmd = tokens[0]
        if cmd == "uci":
            self._emit("id name Toast-Me")
            self._emit("id author gummybearsontoast")
            self._emit(f"option name Model type string default {DEFAULT_MODEL}")
            self._emit("option name MinCount type spin default 2 min 1 max 1000")
            self._emit("option name Temperature type string default 1.0")
            self._emit("option name MaxDepth type spin default 0 min 0 max 64")
            self._emit("option name Hash type spin default 64 min 1 max 4096")
            self._emit(f"info string {self.model_note}")
            self._emit("uciok")
        elif cmd == "setoption":
            self.set_option(tokens, line)
        elif cmd == "position":
            board = parse_position(tokens[1:])
            if board is not None:
                self.board = board
            self._send(line)
        elif cmd == "go":
            book = self.book_move()
            if book:
                move, count = book
                self._emit(f"info string your move: played {count}x in this position")
                self._emit(f"bestmove {move.uci()}")
            else:
                if self.max_depth and "depth" not in tokens and "perft" not in tokens:
                    line = f"{line} depth {self.max_depth}"
                self._send(line)
        elif cmd == "quit":
            self._send("quit")
            return False
        else:  # isready, stop, ucinewgame, d, ...
            self._send(line)
        return True

    def close(self) -> None:
        if self.proc.poll() is None:
            try:
                self._send("quit")
            except BrokenPipeError:
                pass
            self.proc.wait(timeout=5)
        self.relay.join(timeout=2)


def main(argv: list[str] | None = None) -> None:
    p = argparse.ArgumentParser(prog="toast-me", description=__doc__.splitlines()[0])
    p.add_argument("--engine", default=os.environ.get("TOAST_ENGINE", str(DEFAULT_ENGINE)))
    p.add_argument("--model", default=os.environ.get("TOAST_ME_MODEL", str(DEFAULT_MODEL)))
    args = p.parse_args(argv)
    if not Path(args.engine).exists():
        sys.exit(f"toast-me: engine not found at {args.engine} (run `cargo build --release` in engine/)")

    engine = ToastMe(args.engine, args.model)
    try:
        for line in sys.stdin:
            if not engine.handle(line.strip()):
                break
    finally:
        engine.close()


if __name__ == "__main__":
    main()
