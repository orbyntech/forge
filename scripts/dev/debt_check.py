#!/usr/bin/env python3
"""Count known code-quality debt per crate and refuse any increase.

Usage:
    python3 scripts/dev/debt_check.py --check    # exit 1 if any count rose
    python3 scripts/dev/debt_check.py --update   # rewrite the baseline file
    python3 scripts/dev/debt_check.py --report   # print the counts, change nothing

The patterns are the ones in the baseline table of
design/plans/refactor-plan.md (step P2). Each crate under src/forge/crates is
counted on its own, and the counts are compared with
scripts/dev/debt_baseline.json. A count may go down, never up. When a change
lowers a count, run --update and commit the new baseline with it.

The workspace total of each measure is checked too, and it may never rise.
When a pull request moves code between crates, the receiving crate's
figures in the baseline may rise by exactly what the source crate's fall,
with the table in the pull request; the total check catches any transfer
that does not balance.

Only production code is counted. Skipped: files under a crate's tests/,
benches/ or examples/ folder, files named tests.rs or *_tests.rs, and an
inline `#[cfg(test)] mod … {` block from its start to the end of the file
(inline test modules sit at the end of a file in this workspace).
Comment lines (`//`) are skipped too.

Measures:
    state_store_in_api    `state.store` in forge-server/src/api (handlers)
    result_string         `Result<_, String>`
    json_macro            `json!(`
    json_value            `Json<Value>` / `Json<serde_json::Value>`
    unwrap_or_default     `.unwrap_or_default()`
    map_err_to_string     `map_err(|e| e.to_string())`
    system_clock          `SystemTime::now`, `Utc::now`, `Instant::now`
    too_many_arguments    `clippy::too_many_arguments` allows
    allow_attributes      `#[allow(` and `#![allow(`
    files_over_limit      files over 500 lines, not counting tests
    services_pub_fields   public fields on `Services` (forge-server state.rs)

Standard library only.
"""

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRATES = ROOT / "src" / "forge" / "crates"
BASELINE = Path(__file__).resolve().parent / "debt_baseline.json"
LINE_LIMIT = 500

# Measure name -> pattern counted per matching occurrence.
PATTERNS = {
    "result_string": re.compile(r"Result<[^>]*,\s*String>"),
    "json_macro": re.compile(r"\bjson!\s*\("),
    "json_value": re.compile(r"Json<(serde_json::)?Value>"),
    "unwrap_or_default": re.compile(r"\.unwrap_or_default\(\)"),
    "map_err_to_string": re.compile(r"map_err\(\|(\w+)\|\s*\1\.to_string\(\)\)"),
    "system_clock": re.compile(r"\b(SystemTime::now|Utc::now|Instant::now)\b"),
    "too_many_arguments": re.compile(r"clippy::too_many_arguments"),
    "allow_attributes": re.compile(r"#!?\[allow\("),
}
STATE_STORE = re.compile(r"\bstate\.store\b")
TEST_MOD = re.compile(r"^\s*#\[cfg\(test\)\]\s*$")
MOD_OPEN = re.compile(r"^\s*(pub(\([^)]*\))?\s+)?mod\s+\w+\s*\{")
SKIP_DIRS = {"tests", "benches", "examples", "target"}

MEASURES = [
    "state_store_in_api",
    *PATTERNS,
    "files_over_limit",
    "services_pub_fields",
]


def block_end(lines, start):
    """Index of the line that closes the `{` opened on lines[start].

    Counts braces outside strings (raw strings included, across lines), char
    literals and comments. Returns the last line if unbalanced.
    """
    text = "\n".join(lines[start:])
    raw = re.compile(r'b?r(#*)"')
    depth = 0
    pos = 0
    n = len(text)

    while pos < n:
        c = text[pos]
        m = raw.match(text, pos) if c in "br" and (pos == 0 or not text[pos - 1].isalnum()) else None

        if m:
            close = '"' + m.group(1)
            end = text.find(close, m.end())
            pos = n if end < 0 else end + len(close)
        elif c == '"':
            pos += 1

            while pos < n and text[pos] != '"':
                pos += 2 if text[pos] == "\\" else 1

            pos += 1
        elif c == "'":
            # A char literal ('x', '\n', '\u{..}'); otherwise a lifetime
            lit = re.match(r"'(\\u\{[0-9a-fA-F]+\}|\\.|[^\\'])'", text[pos:])
            pos += len(lit.group(0)) if lit else 1
        elif text.startswith("//", pos):
            end = text.find("\n", pos)
            pos = n if end < 0 else end
        elif text.startswith("/*", pos):
            end = text.find("*/", pos + 2)
            pos = n if end < 0 else end + 2
        else:
            if c == "{":
                depth += 1
            elif c == "}":
                depth -= 1

                if depth == 0:
                    return start + text.count("\n", 0, pos)

            pos += 1

    return len(lines) - 1


def production_lines(text):
    """Return the lines of a source file that are not inline test code."""
    lines = text.splitlines()
    out = []
    i = 0

    while i < len(lines):
        # `#[cfg(test)]` followed (maybe after more attributes) by `mod x {`
        if TEST_MOD.match(lines[i]):
            j = i + 1

            while j < len(lines) and lines[j].lstrip().startswith("#["):
                j += 1

            if j < len(lines) and MOD_OPEN.match(lines[j]):
                i = block_end(lines, j) + 1
                continue

        out.append(lines[i])
        i += 1

    return out


def is_test_file(path, crate_dir):
    rel = path.relative_to(crate_dir).parts

    if any(part in SKIP_DIRS for part in rel[:-1]):
        return True

    return path.name == "tests.rs" or path.name.endswith("_tests.rs")


def services_pub_fields(state_rs):
    """Count `pub` fields of `pub struct Services { … }` in state.rs."""
    if not state_rs.exists():
        return 0

    count = 0
    inside = False

    for line in state_rs.read_text(encoding="utf-8").splitlines():
        if line.startswith("pub struct Services {"):
            inside = True
            continue

        if inside and line.startswith("}"):
            break

        if inside and re.match(r"^\s+pub(\([^)]*\))?\s+\w+\s*:", line):
            count += 1

    return count


def crate_dirs():
    return sorted(p.parent for p in CRATES.glob("*/*/Cargo.toml"))


def count_crate(crate_dir):
    counts = dict.fromkeys(MEASURES, 0)
    api_dir = crate_dir / "src" / "api"

    for path in sorted(crate_dir.rglob("*.rs")):
        if is_test_file(path, crate_dir):
            continue

        lines = production_lines(path.read_text(encoding="utf-8"))

        if len(lines) > LINE_LIMIT:
            counts["files_over_limit"] += 1

        in_api = api_dir in path.parents

        for line in lines:
            if line.lstrip().startswith("//"):
                continue

            for name, pattern in PATTERNS.items():
                counts[name] += len(pattern.findall(line))

            if in_api:
                counts["state_store_in_api"] += len(STATE_STORE.findall(line))

    counts["services_pub_fields"] = services_pub_fields(crate_dir / "src" / "state.rs")

    return counts


def measure():
    result = {}

    for crate_dir in crate_dirs():
        counts = count_crate(crate_dir)

        # Keep the baseline short: only measures with a non-zero count
        nonzero = {k: v for k, v in counts.items() if v}

        if nonzero:
            result[crate_dir.name] = nonzero

    return result


# Label of the workspace totals in the check's output.
WORKSPACE = "workspace total"


def totals(data):
    out = dict.fromkeys(MEASURES, 0)

    for counts in data.values():
        for name, value in counts.items():
            out[name] = out.get(name, 0) + value

    return out


def print_report(data):
    width = max(len(m) for m in MEASURES)

    for name, value in totals(data).items():
        print(f"  {name:<{width}}  {value:>6}")


def check(current, baseline):
    """Return (rises, falls) as lists of (crate, measure, old, new)."""
    rises = []
    falls = []

    for crate in sorted(set(current) | set(baseline)):
        now = current.get(crate, {})
        before = baseline.get(crate, {})

        for name in MEASURES:
            old = before.get(name, 0)
            new = now.get(name, 0)

            if new > old:
                rises.append((crate, name, old, new))
            elif new < old:
                falls.append((crate, name, old, new))

    # A total may never rise, whatever moved between crates
    now_total = totals(current)
    before_total = totals(baseline)

    for name in MEASURES:
        old = before_total.get(name, 0)
        new = now_total.get(name, 0)

        if new > old:
            rises.append((WORKSPACE, name, old, new))

    return rises, falls


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", action="store_true", help="fail if any count rose")
    mode.add_argument("--update", action="store_true", help="rewrite the baseline")
    mode.add_argument("--report", action="store_true", help="print the totals")
    args = parser.parse_args()

    current = measure()

    if args.report:
        print_report(current)

        return 0

    if args.update:
        BASELINE.write_text(json.dumps(current, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        print(f"wrote {BASELINE.relative_to(ROOT)}")
        print_report(current)

        return 0

    if not BASELINE.exists():
        print(f"error: {BASELINE.relative_to(ROOT)} is missing; run --update", file=sys.stderr)

        return 2

    baseline = json.loads(BASELINE.read_text(encoding="utf-8"))
    rises, falls = check(current, baseline)

    for crate, name, old, new in rises:
        print(f"debt rose: {crate}: {name} {old} -> {new}")

    if rises:
        print(
            "\nThese counts may only go down (CLAUDE.md, design/plans/refactor-plan.md step P2)."
            "\nRemove the new occurrences; scripts/dev/debt_check.py describes each measure.",
            file=sys.stderr,
        )

        return 1

    if falls:
        print("debt went down; commit the new baseline with this change:")

        for crate, name, old, new in falls:
            print(f"  {crate}: {name} {old} -> {new}")

        print("  python3 scripts/dev/debt_check.py --update")

    print("debt check passed")

    return 0


if __name__ == "__main__":
    sys.exit(main())
