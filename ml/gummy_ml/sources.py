"""Fetchers for Chess.com and Lichess.

Both sync incrementally:
- Chess.com serves one archive per month. Past months never change, so each
  finished month is fetched once and remembered; the current month is
  re-fetched every time.
- Lichess supports `since=<ms>`, so only games newer than the last stored one
  are requested.

HTTP goes through an injectable `get` function so tests run offline.
"""

from __future__ import annotations

import json
import os
import sqlite3
import time
from datetime import datetime, timezone
from typing import Callable, Protocol

import requests

from . import db

# Chess.com asks API clients to identify themselves with contact info.
# Set GUMMY_CONTACT to your email or GitHub URL.
USER_AGENT = f"toast-chess-importer/0.1 (personal project; {os.environ.get('GUMMY_CONTACT', 'no contact set')})"


class Response(Protocol):
    status_code: int
    text: str

    def json(self): ...


HttpGet = Callable[..., Response]


def default_get(url: str, headers: dict | None = None, params: dict | None = None) -> Response:
    """GET with retries and polite backoff on rate limiting (HTTP 429)."""
    headers = {"User-Agent": USER_AGENT, **(headers or {})}
    for attempt in range(5):
        resp = requests.get(url, headers=headers, params=params, timeout=60)
        if resp.status_code == 429:
            time.sleep(60 if "lichess" in url else 2**attempt)
            continue
        return resp
    return resp


# ---------------------------------------------------------------- Chess.com


def sync_chesscom(conn: sqlite3.Connection, username: str, get: HttpGet = default_get, log=print) -> int:
    user = username.lower()
    resp = get(f"https://api.chess.com/pub/player/{user}/games/archives")
    if resp.status_code == 404:
        log(f"chess.com: user '{username}' not found")
        return 0
    archives: list[str] = resp.json().get("archives", [])

    done_key = f"chesscom:{user}:done_months"
    done = set(json.loads(db.get_state(conn, done_key) or "[]"))
    current_month = datetime.now(timezone.utc).strftime("%Y/%m")

    added = 0
    for url in archives:
        month = "/".join(url.rstrip("/").split("/")[-2:])  # "YYYY/MM"
        if month in done:
            continue
        pgn_resp = get(f"{url}/pgn")
        if pgn_resp.status_code != 200:
            log(f"chess.com: {month} -> HTTP {pgn_resp.status_code}, will retry next sync")
            continue
        records = db.parse_pgn_stream(pgn_resp.text, "chesscom", username)
        n = db.insert_games(conn, records)
        added += n
        log(f"chess.com: {month}: {len(records)} games ({n} new)")
        if month < current_month:
            done.add(month)
            db.set_state(conn, done_key, json.dumps(sorted(done)))
    return added


# ------------------------------------------------------------------ Lichess


def sync_lichess(
    conn: sqlite3.Connection,
    username: str,
    get: HttpGet = default_get,
    token: str | None = None,
    log=print,
) -> int:
    user = username.lower()
    params = {"clocks": "true", "opening": "true", "sort": "dateAsc"}
    since_key = f"lichess:{user}:since_ms"
    since = db.get_state(conn, since_key)
    if since:
        params["since"] = since

    headers = {"Accept": "application/x-chess-pgn"}
    if token:  # optional personal token: faster rate limits
        headers["Authorization"] = f"Bearer {token}"

    resp = get(f"https://lichess.org/api/games/user/{user}", headers=headers, params=params)
    if resp.status_code == 404:
        log(f"lichess: user '{username}' not found")
        return 0
    if resp.status_code != 200:
        log(f"lichess: HTTP {resp.status_code}")
        return 0

    records = db.parse_pgn_stream(resp.text, "lichess", username)
    added = db.insert_games(conn, records)
    log(f"lichess: {len(records)} games ({added} new)")

    latest = max((r.played_at for r in records if r.played_at), default=None)
    if latest:
        ms = int(datetime.fromisoformat(latest).timestamp() * 1000) + 1
        db.set_state(conn, since_key, str(ms))
    return added
