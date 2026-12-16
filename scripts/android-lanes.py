#!/usr/bin/env python3
"""Enforces docs/android/lanes.toml: which lane may change which file."""

import argparse
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LANES = ROOT / "docs/android/lanes.toml"
BASE_TAG = "android-contract-1"


def pattern(glob: str) -> re.Pattern[str]:
    """Compiles a lanes.toml glob, where `**` crosses folders and `*` does not."""
    out, index = "", 0
    while index < len(glob):
        if glob.startswith("**", index):
            out += ".*"
            index += 2
        elif glob[index] == "*":
            out += "[^/]*"
            index += 1
        else:
            out += re.escape(glob[index])
            index += 1
    return re.compile(out + r"\Z")


def matches(path: str, globs: list[str]) -> bool:
    return any(pattern(glob).match(path) for glob in globs)


def load() -> dict:
    with LANES.open("rb") as file:
        return tomllib.load(file)


def entry(table: dict, lane: str) -> dict:
    """Finds a lane by id, or the frozen `contract` table."""
    if lane == "contract":
        return table["contract"]
    if lane not in table["lanes"]:
        names = ", ".join(sorted(table["lanes"]))
        sys.exit(f"unknown lane {lane!r}. Lanes: contract, {names}")
    return table["lanes"][lane]


def git(root: Path, *args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(root), *args], check=True, capture_output=True, text=True
    ).stdout


def base_of(root: Path, asked: str | None) -> str:
    """The commit a lane branched from: the one asked for, the contract tag, or main."""
    if asked:
        return asked
    tagged = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "-q", "--verify", f"refs/tags/{BASE_TAG}"],
        capture_output=True,
        text=True,
    )
    if tagged.returncode == 0:
        return BASE_TAG
    return git(root, "merge-base", "HEAD", "main").strip()


def changed(root: Path, base: str) -> list[str]:
    """Every path changed since `base`, committed or not, including untracked files."""
    paths = set(git(root, "diff", "--name-only", "--no-renames", base).splitlines())
    paths |= set(git(root, "ls-files", "--others", "--exclude-standard").splitlines())
    return sorted(paths)


def own_files(lane: str) -> list[str]:
    """What PLAN.md section 3 lets every lane add: its requests, report and strings."""
    return [
        f"docs/android/requests/{lane}-*.md",
        f"docs/android/reports/{lane}.md",
        f"assets/i18n/en-US/android-{lane}.ftl",
    ]


def check(args: argparse.Namespace) -> int:
    """Rejects a diff that leaves the lane's paths."""
    table = load()
    lane = entry(table, args.lane)
    root = Path(args.root).resolve() if args.root else ROOT
    allowed, excluded = lane.get(args.repo, []), lane.get("except", [])
    if args.repo == "sonora" and args.lane != "contract":
        allowed = [*allowed, *own_files(args.lane)]
    outside = [
        path
        for path in changed(root, base_of(root, args.base))
        if not matches(path, allowed) or matches(path, excluded)
    ]
    if outside:
        print(f"{args.lane}: {len(outside)} path(s) outside this lane:")
        for path in outside:
            print(f"  {path}")
        return 1
    print(f"{args.lane}: ok")
    return 0


def creatable_from(glob: str) -> Path:
    """The folder that must exist for a lane to create what `glob` names. For `dir/**` that is
    the parent of `dir`, since the lane owns `dir` and can make it."""
    fixed = []
    for part in glob.split("/"):
        if "*" in part:
            break
        fixed.append(part)
    if len(fixed) == len(glob.split("/")):
        fixed.pop()
    elif fixed and glob.endswith("/**"):
        fixed.pop()
    return Path(*fixed) if fixed else Path(".")


def verify(args: argparse.Namespace) -> int:
    """Confirms every Sonora lane path exists or has a parent its lane can create."""
    table = load()
    root = Path(args.root).resolve() if args.root else ROOT
    missing = []
    total = 0
    sections = [("contract", table["contract"]), *table["lanes"].items()]
    for name, lane in sections:
        for glob in lane.get("sonora", []):
            total += 1
            if "*" not in glob and (root / glob).exists():
                continue
            parent = creatable_from(glob)
            if not (root / parent).is_dir():
                missing.append((name, glob, str(parent)))
    for name, glob, parent in missing:
        print(f"{name}: {glob} has no parent ({parent})")
    print(f"{total} paths checked, {len(missing)} without a usable parent")

    tracked = git(root, "ls-files", "--cached", "--others", "--exclude-standard").splitlines()
    shared = [p for p in tracked if p.startswith(("crates/ui/", "crates/views/"))]
    owners_wrong = 0
    for path in shared:
        owners = [
            name
            for name, lane in sections
            if matches(path, lane.get("sonora", [])) and not matches(path, lane.get("except", []))
        ]
        if len(owners) != 1:
            owners_wrong += 1
            print(f"{path}: owned by {owners or 'nobody'}")
    print(f"{len(shared)} ui and views files checked, {owners_wrong} without exactly one owner")
    return 1 if missing or owners_wrong else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)

    checking = commands.add_parser("check", help="reject changes outside a lane")
    checking.add_argument("lane")
    checking.add_argument("--repo", choices=["sonora", "gpui"], default="sonora")
    checking.add_argument("--root", help="checkout to inspect, by default this one")
    checking.add_argument("--base", help=f"commit to diff from, by default {BASE_TAG}")
    checking.set_defaults(run=check)

    verifying = commands.add_parser("verify", help="check lanes.toml against the tree")
    verifying.add_argument("--root", help="checkout to inspect, by default this one")
    verifying.set_defaults(run=verify)

    args = parser.parse_args()
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main())
