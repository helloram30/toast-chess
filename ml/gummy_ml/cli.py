"""Command line: `gummy import`, `gummy stats`, `gummy export-positions`."""

from __future__ import annotations

import argparse
import os
import sys

from . import DEFAULT_USERNAME, db, positions, sources


def cmd_import(args: argparse.Namespace) -> None:
    conn = db.connect(args.db)
    total = 0
    if not args.skip_chesscom:
        total += sources.sync_chesscom(conn, args.chesscom)
    if not args.skip_lichess:
        total += sources.sync_lichess(conn, args.lichess, token=os.environ.get("LICHESS_TOKEN"))
    print(f"\nDone: {total} new games. Database: {args.db}")


def cmd_stats(args: argparse.Namespace) -> None:
    conn = db.connect(args.db)
    print(f"{'source':<10}{'games':>8}{'wins':>8}{'draws':>8}{'losses':>8}   first → last")
    for row in conn.execute(
        """SELECT source, COUNT(*) AS n,
                  SUM((user_color='white' AND result='1-0') OR (user_color='black' AND result='0-1')) AS w,
                  SUM(result='1/2-1/2') AS d,
                  SUM((user_color='white' AND result='0-1') OR (user_color='black' AND result='1-0')) AS l,
                  MIN(substr(played_at,1,10)) AS first, MAX(substr(played_at,1,10)) AS last
           FROM games GROUP BY source"""
    ):
        print(f"{row['source']:<10}{row['n']:>8}{row['w']:>8}{row['d']:>8}{row['l']:>8}   {row['first']} → {row['last']}")

    print("\nMost played openings:")
    for row in conn.execute(
        "SELECT eco, opening, COUNT(*) AS n FROM games WHERE eco != '' "
        "GROUP BY eco ORDER BY n DESC LIMIT 10"
    ):
        print(f"  {row['eco']:<5}{row['n']:>5}  {row['opening'][:60]}")


def cmd_export(args: argparse.Namespace) -> None:
    conn = db.connect(args.db)
    n = positions.export_jsonl(conn, args.out, min_ply=args.min_ply)
    print(f"Wrote {n} training examples to {args.out}")


def main(argv: list[str] | None = None) -> None:
    p = argparse.ArgumentParser(prog="gummy", description=__doc__)
    p.add_argument("--db", default="games.sqlite", help="SQLite file (default: games.sqlite)")
    sub = p.add_subparsers(dest="command", required=True)

    imp = sub.add_parser("import", help="fetch new games from Chess.com and Lichess")
    imp.add_argument("--chesscom", default=DEFAULT_USERNAME)
    imp.add_argument("--lichess", default=DEFAULT_USERNAME)
    imp.add_argument("--skip-chesscom", action="store_true")
    imp.add_argument("--skip-lichess", action="store_true")
    imp.set_defaults(func=cmd_import)

    st = sub.add_parser("stats", help="summary of your imported games")
    st.set_defaults(func=cmd_stats)

    ex = sub.add_parser("export-positions", help="write (FEN, your move) pairs as JSONL")
    ex.add_argument("--out", default="positions.jsonl")
    ex.add_argument("--min-ply", type=int, default=0, help="skip the first N plies (opening book moves)")
    ex.set_defaults(func=cmd_export)

    args = p.parse_args(argv)
    args.func(args)


if __name__ == "__main__":
    sys.exit(main())
