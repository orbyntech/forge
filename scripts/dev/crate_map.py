#!/usr/bin/env python3
"""Count references between the product areas of forge-server.

The crate map in ARCHITECTURE.md section 7 groups forge-server's modules
into the service crates they move to (refactor plan, step S1). This script
counts, for each pair of groups, how often a module of one names a module of
the other, so the map can be re-checked as the code changes, and lists every
reference that leaves one area, which is step 1 of the plan's extraction
procedure. With `--area`, it also lists the crates the area names that a
service crate may not depend on (the HTTP stack, the store and the other
adapters, and other service crates), which `crate::` paths do not show.

A reference is one `crate::<module>` path (or `super::<module>` from a
top-level file, or `crate::jobs::<job>` / `super::<job>` inside `jobs/`) on a
production line: test files and inline `#[cfg(test)]` modules are skipped,
and so are comments. A `use crate::{a, b}` group counts once per module.

Usage (standard library only, from anywhere in the repository):

    python3 scripts/dev/crate_map.py              # matrix between the groups
    python3 scripts/dev/crate_map.py --area stacks  # every reference leaving it
    python3 scripts/dev/crate_map.py --pair workloads stacks  # both directions
"""
from __future__ import annotations

import argparse
import collections
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from _common import RUST  # noqa: E402
from debt_check import MOD_OPEN, TEST_MOD, block_end  # noqa: E402

SRC = RUST / "crates" / "apps" / "forge-server" / "src"

# The map in ARCHITECTURE.md section 7. A top-level module is named as it is
# in `lib.rs`; a job handler as `jobs::<file>`. Modules not listed stay in
# forge-server (the API, the agent hub, configuration, start-up, wiring).
GROUPS: dict[str, list[str]] = {
    "workloads": [
        "deploy", "reconcile", "service_adopt", "service_console", "service_convert", "service_files",
        "service_jobs", "service_ports", "service_spec", "privileged_approval", "tag_watch", "registries",
        "container_runtime", "docker_resources", "webhooks", "app_roots", "store_upgrade",
        "jobs::app", "jobs::deploy", "jobs::docker_op",
    ],
    "stacks": [
        "stacks", "stack_apply", "stack_states", "stack_tag_watch", "swarm_stacks",
        "jobs::stack", "jobs::stack_rollout", "jobs::swarm_rollout", "jobs::swarm_service",
        "jobs::swarm_stack",
    ],
    "ingress": ["endpoints"],
    "nodes": [
        "agent_dist", "agent_keys", "agent_update_overview", "agent_update_policy", "facts", "names",
        "node_addresses", "node_logins", "node_rpc",
        "swarm", "jobs::swarm",
        "jobs::node_bootstrap", "jobs::node_op", "jobs::agent_command", "jobs::agent_rollout",
        "jobs::agent_update", "jobs::package", "jobs::docker_endpoint", "jobs::diagnostics",
    ],
    "remote": ["tunnels", "container_exec", "docker_engine", "file_transport"],
    "telemetry": [
        "analytics_control", "analytics_install", "analytics_tuning", "analytics_worker", "logs", "log_signals",
        "container_telemetry", "metrics", "telemetry_nodes",
    ],
    "identity": [
        "throttle", "challenge", "captcha", "password_recovery", "mfa_config", "access", "console_access",
        "system_email",
    ],
    "health": [
        "health_ingest", "health_secrets", "app_health_status", "measures", "alerting", "notifying", "notify_mail",
    ],
}
SERVER = "server"

# The service crate (or crates) each area moves into: an area may name them.
OWN: dict[str, set[str]] = {
    "identity": {"forge_identity"},
    "telemetry": {"forge_telemetry"},
    "health": {"forge_health", "forge_alerts"},
    "ingress": {"forge_ingress"},
    "nodes": {"forge_nodes"},
}

# Crates a service crate depends on only through `forge-core` ports. The
# protocol crates (`forge_analytics_proto` among them), `forge_secrets` and
# `forge_pki` are allowed: ARCHITECTURE.md lets a service use the protocol
# layer and lower services (#238).
FORBIDDEN = (
    "axum", "hyper", "tower", "tower_http", "sqlx", "forge_store", "forge_docker", "forge_ssh",
    "forge_analytics", "forge_authz", "forge_alerts", "forge_audit", "forge_jobs",
    "forge_plugin_host", "forge_files", "forge_health", "forge_rules", "forge_identity",
    "forge_file_gateway",
)
# `name::path`, `use name;`, `use name as x;` and `extern crate name`.
EXTERNAL_RE = re.compile(r"\b(" + "|".join(FORBIDDEN) + r")\b(?=::|\s*;|\s+as\b)")

MODULE_OF = {m: g for g, mods in GROUPS.items() for m in mods}
PATH_RE = re.compile(r"\b(crate|super)::(\{[^}]*\}|\w+)(?:::(\{[^}]*\}|\w+))?")
WORD_RE = re.compile(r"\w+")


def module_of_file(path: Path) -> str:
    """The module name a source file belongs to (`stacks`, `jobs::stack`, `api`)."""
    rel = path.relative_to(SRC).parts

    if rel[0] == "jobs" and len(rel) > 1 and rel[1] != "mod.rs":
        return "jobs::" + Path(rel[1]).stem

    return Path(rel[0]).stem


def group_of(module: str) -> str:
    return MODULE_OF.get(module, SERVER)


def production(text: str) -> list[str]:
    """The file's lines with inline test modules and `//` comments blanked."""
    lines = text.splitlines()
    out = list(lines)
    i = 0

    while i < len(lines):
        if TEST_MOD.match(lines[i]):
            j = i + 1

            while j < len(lines) and lines[j].lstrip().startswith("#["):
                j += 1

            if j < len(lines) and MOD_OPEN.match(lines[j]):
                end = block_end(lines, j)

                for k in range(i, end + 1):
                    out[k] = ""

                i = end + 1
                continue

        out[i] = strip_comment(lines[i])
        i += 1

    return out


def strip_comment(line: str) -> str:
    """The line without a trailing `//` comment; `//` inside a string literal stays."""
    in_str = False
    i = 0

    while i < len(line):
        c = line[i]

        if in_str and c == "\\":
            i += 2
            continue

        if c == '"':
            in_str = not in_str
        elif not in_str and line.startswith("//", i):
            return line[:i]

        i += 1

    return line


def targets(line: str, here: str) -> set[str]:
    """The modules one line names, as `module` or `jobs::<job>`."""
    found = set()
    in_jobs = here.startswith("jobs::")

    for root, first, second in PATH_RE.findall(line):
        firsts = WORD_RE.findall(first)

        # `super::` means the crate root only from a top-level file
        if root == "super" and not in_jobs and "::" not in here:
            root = "crate"

        if root == "super" and in_jobs:
            found.update("jobs::" + w for w in firsts if "jobs::" + w in MODULE_OF)
            continue

        if root != "crate":
            continue

        for w in firsts:
            if w == "jobs" and second:
                found.update("jobs::" + s for s in WORD_RE.findall(second))
            elif w != "jobs":
                found.add(w)

    return found


def references() -> list[tuple[str, str, Path, int, str]]:
    """(from module, to module, file, line number, line) for every cross-module reference."""
    out = []

    for path in sorted(SRC.rglob("*.rs")):
        if path.name == "tests.rs" or path.name.endswith("_tests.rs") or "tests" in path.relative_to(SRC).parts[:-1]:
            continue

        here = module_of_file(path)

        for n, line in enumerate(production(path.read_text(encoding="utf-8")), 1):
            for to in targets(line, here):
                if to != here:
                    out.append((here, to, path, n, line.strip()))

    return out


def external(area: str) -> list[tuple[str, str, Path, int, str]]:
    """(module, crate, file, line number, line) for each forbidden crate an area's module names."""
    out = []

    for path in sorted(SRC.rglob("*.rs")):
        if path.name == "tests.rs" or path.name.endswith("_tests.rs") or "tests" in path.relative_to(SRC).parts[:-1]:
            continue

        here = module_of_file(path)

        if group_of(here) != area:
            continue

        for n, line in enumerate(production(path.read_text(encoding="utf-8")), 1):
            for krate in sorted(set(EXTERNAL_RE.findall(line)) - OWN.get(area, set())):
                out.append((here, krate, path, n, line.strip()))

    return out


def matrix(refs) -> None:
    names = [*GROUPS, SERVER]
    counts = collections.Counter((group_of(f), group_of(t)) for f, t, *_ in refs)
    width = max(map(len, names)) + 1
    print("References from the row's group to the column's group (production code only).\n")
    print("from \\ to".ljust(width) + "".join(n[:9].rjust(10) for n in names))

    for f in names:
        print(f.ljust(width) + "".join(str(counts[(f, t)] if f != t else "-").rjust(10) for t in names))

    between = sum(c for (f, t), c in counts.items() if f != t and SERVER not in (f, t))
    print(f"\nBetween the service groups: {between}")
    print(f"From forge-server into the groups: {sum(c for (f, t), c in counts.items() if f == SERVER and t != SERVER)}")
    print(f"From the groups into forge-server: {sum(c for (f, t), c in counts.items() if t == SERVER and f != SERVER)}")


def listing(refs, wanted) -> None:
    for f, t, path, n, line in refs:
        if wanted(group_of(f), group_of(t)):
            rel = path.relative_to(RUST)
            print(f"{group_of(f)}:{f} -> {group_of(t)}:{t}  {rel}:{n}  {line[:110]}")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--area", choices=[*GROUPS], help="list every reference leaving this area")
    ap.add_argument("--pair", nargs=2, choices=[*GROUPS], help="list the references between two areas")
    args = ap.parse_args()
    refs = references()

    if args.area:
        listing(refs, lambda f, t: f == args.area and t != args.area)

        for f, krate, path, n, line in external(args.area):
            print(f"{args.area}:{f} -> crate {krate}  {path.relative_to(RUST)}:{n}  {line[:110]}")
    elif args.pair:
        a, b = args.pair
        listing(refs, lambda f, t: {f, t} == {a, b})
    else:
        matrix(refs)

    return 0


if __name__ == "__main__":
    sys.exit(main())
