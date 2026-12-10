"""SQLite storage for games from both sites, deduplicated by a stable ID."""

from __future__ import annotations

import hashlib
import io
import re
import sqlite3
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path

import chess.pgn

SCHEMA = """
CREATE TABLE IF NOT EXISTS games (
    id            TEXT PRIMARY KEY,      -- "<source>:<site game id>"
    source        TEXT NOT NULL,         -- "chesscom" | "lichess"
    played_at     TEXT,                  -- ISO-8601 UTC
    white         TEXT,
    black         TEXT,
    white_elo     INTEGER,
    black_elo     INTEGER,
    result        TEXT,                  -- "1-0" | "0-1" | "1/2-1/2" | "*"
    time_control  TEXT,
    eco           TEXT,
    opening       TEXT,
    termination   TEXT,
    user_color    TEXT,                  -- "white" | "black" | NULL
    pgn           TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS games_played_at ON games(played_at);

-- Bookkeeping for incremental sync (e.g. which Chess.com months are done).
CREATE TABLE IF NOT EXISTS sync_state (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"""


@dataclass
class GameRecord:
    id: str
    source: str
    played_at: str | None
    white: str
    black: str
    white_elo: int | None
    black_elo: int | None
    result: str
    time_control: str
    eco: str
    opening: str
    termination: str
    user_color: str | None
    pgn: str


def connect(path: str | Path) -> sqlite3.Connection:
    conn = sqlite3.connect(path)
    conn.row_factory = sqlite3.Row
    conn.executescript(SCHEMA)
    return conn


def _int_or_none(value: str | None) -> int | None:
    try:
        return int(value) if value not in (None, "", "?") else None
    except ValueError:
        return None


def _played_at(headers: chess.pgn.Headers) -> str | None:
    date = headers.get("UTCDate") or headers.get("Date")
    time = headers.get("UTCTime") or headers.get("StartTime") or "00:00:00"
    if not date or "?" in date:
        return None
    try:
        dt = datetime.strptime(f"{date} {time}", "%Y.%m.%d %H:%M:%S")
    except ValueError:
        return None
    return dt.replace(tzinfo=timezone.utc).isoformat()


_CHESSCOM_ID = re.compile(r"chess\.com/game/(?:live|daily)/(\d+)")
_LICHESS_ID = re.compile(r"lichess\.org/([A-Za-z0-9]{8})")


def game_id(source: str, headers: chess.pgn.Headers, pgn_text: str) -> str:
    """A stable ID, so re-importing the same game never duplicates it."""
    link = headers.get("Link", "") + " " + headers.get("Site", "")
    pattern = _CHESSCOM_ID if source == "chesscom" else _LICHESS_ID
    match = pattern.search(link)
    if match:
        return f"{source}:{match.group(1)}"
    digest = hashlib.sha1(pgn_text.encode()).hexdigest()[:16]
    return f"{source}:sha1-{digest}"


def parse_pgn_stream(text: str, source: str, username: str) -> list[GameRecord]:
    """Parses a multi-game PGN string into records."""
    records = []
    stream = io.StringIO(text)
    user = username.lower()
    while True:
        game = chess.pgn.read_game(stream)
        if game is None:
            break
        if game.errors:
            continue  # skip unparseable games rather than importing garbage
        h = game.headers
        pgn_text = str(game)
        white, black = h.get("White", "?"), h.get("Black", "?")
        user_color = "white" if white.lower() == user else "black" if black.lower() == user else None
        records.append(
            GameRecord(
                id=game_id(source, h, pgn_text),
                source=source,
                played_at=_played_at(h),
                white=white,
                black=black,
                white_elo=_int_or_none(h.get("WhiteElo")),
                black_elo=_int_or_none(h.get("BlackElo")),
                result=h.get("Result", "*"),
                time_control=h.get("TimeControl", ""),
                eco=h.get("ECO", ""),
                opening=h.get("Opening", "") or h.get("ECOUrl", "").rsplit("/", 1)[-1].replace("-", " "),
                termination=h.get("Termination", ""),
                user_color=user_color,
                pgn=pgn_text,
            )
        )
    return records


def insert_games(conn: sqlite3.Connection, records: list[GameRecord]) -> int:
    """Inserts records, ignoring ones already stored. Returns the number added."""
    before = conn.total_changes
    conn.executemany(
        """INSERT OR IGNORE INTO games
           (id, source, played_at, white, black, white_elo, black_elo, result,
            time_control, eco, opening, termination, user_color, pgn)
           VALUES (:id, :source, :played_at, :white, :black, :white_elo, :black_elo,
                   :result, :time_control, :eco, :opening, :termination, :user_color, :pgn)""",
        [r.__dict__ for r in records],
    )
    conn.commit()
    return conn.total_changes - before


def get_state(conn: sqlite3.Connection, key: str) -> str | None:
    row = conn.execute("SELECT value FROM sync_state WHERE key = ?", (key,)).fetchone()
    return row["value"] if row else None


def set_state(conn: sqlite3.Connection, key: str, value: str) -> None:
    conn.execute(
        "INSERT INTO sync_state(key, value) VALUES (?, ?) "
        "ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        (key, value),
    )
    conn.commit()
