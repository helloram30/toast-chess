"""Rating history for a Lichess account (e.g. your bot), from the public API."""

from __future__ import annotations

from datetime import date

from .sources import HttpGet, default_get


def fetch_history(username: str, get: HttpGet = default_get) -> dict[str, list[tuple[date, int]]]:
    resp = get(f"https://lichess.org/api/user/{username}/rating-history")
    if resp.status_code != 200:
        raise RuntimeError(f"lichess: HTTP {resp.status_code} for user '{username}'")
    history = {}
    for perf in resp.json():
        # Points are [year, month (0-based), day, rating].
        points = [(date(y, m + 1, d), r) for y, m, d, r in perf.get("points", [])]
        if points:
            history[perf["name"]] = points
    return history


def format_history(username: str, history: dict[str, list[tuple[date, int]]]) -> str:
    if not history:
        return f"{username}: no rated games yet"
    lines = [f"{username}", f"{'':<14}{'start':>7}{'now':>7}{'peak':>7}{'change':>8}   since"]
    for name, pts in sorted(history.items(), key=lambda kv: -len(kv[1])):
        first, last = pts[0][1], pts[-1][1]
        peak = max(r for _, r in pts)
        lines.append(f"{name:<14}{first:>7}{last:>7}{peak:>7}{last - first:>+8}   {pts[0][0]}")
    return "\n".join(lines)
