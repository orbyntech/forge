# CLAUDE.md: Orbyn Forge

Guidance for AI coding agents and human contributors working in this repository.
More specific rules live next to the code: [`src/console/CLAUDE.md`](src/console/CLAUDE.md)
and [`docs/CLAUDE.md`](docs/CLAUDE.md). The website lives in its own repository,
`github.com/orbyntech/forge-website`.

## Project

Orbyn Forge is an open-source (Apache-2.0) Rust orchestration layer for
Windows and Linux fleets. It drives existing engines (Docker, K3s, Caddy,
PowerDNS, guacd, databases) and never reimplements them.

- **Built so far:** the core foundation (identity, Cedar authorization,
  agents, durable jobs, audit, plugins, the console) and the features on top
  of it: services and release rollouts, compose stacks and Swarm, sites and
  ingress, cluster networking and DNS, the file explorer and SFTP gateway,
  terminals and port tunnels, health checks, alerts and notifications, logs
  and analytics, the `forge` CLI and the MCP endpoint. `README.md` has the
  feature table.
- **Read first:** `ARCHITECTURE.md`, then `DECISIONS.md`. The product plan is
  `design/plans/inital_plan.md`.
- **Refactor paused:** `design/plans/refactor-plan.md` is the plan for code
  quality, crate structure and build speed. It stopped on 2026-12-09 before it
  was finished: its Status table says which steps are done and what each
  unfinished one has left, and `design/plans/refactor-parked.md` lists the
  open questions. `design/plans/code-quality.md` is the detailed work list.
  `forge-server` still holds the areas that did not move (workloads and part
  of nodes); new work must not add to them.
- **Repository:** `github.com/orbyntech/forge` holds the source, releases and
  issues. Contributors fork it and open PRs into `develop` (see Workflow and
  `CONTRIBUTING.md`).

## Layout

The repository holds three projects. The root keeps only what applies to all
of them (README, licence, CI, scripts, design notes).

- `src/forge/` is the Rust workspace. It is self-contained: `Cargo.toml`,
  `Cargo.lock`, `rust-toolchain.toml`, `rustfmt.toml`, `deny.toml`,
  `Cross.toml`, `.cargo/` and `target/` all live there. Run `cargo` from it.
- `src/console/` is the web console (React, TypeScript, Vite).
- `docs/` is the documentation site.

New crates go in the matching `src/forge/crates/<layer>/`; the workspace globs
pick them up. Don't put Rust crates, Cargo files or a second workspace
anywhere else, and don't add new top-level folders for code.

| Path | Contents |
| --- | --- |
| `src/forge/crates/domain/forge-core` | Types, typed ids, access vocabulary, **ports** (traits). No I/O. |
| `src/forge/crates/services/*` | `forge-authz` (Cedar), `forge-audit`, `forge-identity`, `forge-telemetry`, `forge-jobs`, `forge-pki`, `forge-secrets`, `forge-plugin-host`, `forge-files`, `forge-health`, `forge-alerts`, `forge-activity`, `forge-rules`, `forge-remote`, `forge-remote-policy`, `forge-command-log`, `forge-datastore`, `forge-ingress`, `forge-nodes`, `forge-stacks`, `forge-deploy-log`, `forge-agents`. Feature logic belongs here, one crate per product area |
| `src/forge/crates/adapters/*` | `forge-store` (sqlx repositories and migrations; SQLite default, `postgres` feature), `forge-docker`, `forge-registry`, `forge-ssh`, `forge-analytics*` |
| `src/forge/crates/protocol/*` | `forge-proto` (agent wire protocol), `forge-sdk` (WIT, manifest, signing, release feed), `forge-api-types` (REST bodies shared by the server and the CLI, D-216), `forge-catalog` |
| `src/forge/crates/apps/*` | `forge-server` (HTTP API, agent hub, start-up and the composition root `src/state.rs`), `forge-agent` (+ helper), `forge-cli`, `forge-dns`, `forge-plugin-runner`, `forge-analytics-worker`, `forge-file-gateway` |
| `src/forge/tools/fleet-sim` | Fleet benchmark (never shipped) |
| `src/forge/plugins/uptime-probe` | Sample signed plugin (component WAT) |
| `src/console` | Web console: React, TypeScript, Vite |
| `docs/` | Astro Starlight docs, served at `/docs/` |
| `design/` | Product plans (`plans/`), the full text of older decisions (`decisions/`) and brand assets (`branding/`) |
| `.claude-plugin/` | Marketplace file that offers the Claude plugin in `scripts/packaging/claude-plugin/` (D-372) |
| `scripts/` | Packaging (`packaging/`), CI helpers (`ci/`), developer tools (`dev/`), test labs (`lab/`, `setup_testing/`) |
| `.claude/agents/` | Subagent definitions for this repo |

## Commands

```sh
# Gate: run all of these before you push. Rust commands run in src/forge;
# the others from the repository root.
cd src/forge
cargo fmt --all
python3 ../../scripts/dev/style_check.py --check      # blank-line rules below (--fix inserts them)
python3 ../../scripts/dev/debt_check.py --check       # debt counts may only go down (--update after lowering one)
cargo clippy --workspace --all-targets -- -D warnings   # alias: cargo lint
cargo test --workspace                                  # includes kill-and-resume tests
cargo deny check && cargo audit
cd ../..
docker run --rm -v "$PWD":/repo zricethezav/gitleaks:v8.21.2 dir /repo --no-banner   # secret scan (.gitleaks.toml)
(cd src/console && npm ci && npm run lint && npm run build && npm test)
(cd docs && npm ci && npm run build)                    # must have no broken links

# While iterating (in src/forge)
cargo ck                          # check, no linking
cargo check -p <crate> && cargo test -p <crate>
cargo nextest run -p forge-server                       # the same tests, one process each: faster on many cores

# Builds (in src/forge)
cargo build --profile perf -p forge-server             # optimised local build
cargo build --release -p forge-server -p forge-agent -p forge-plugin-runner -p forge-analytics-worker -p fleet-sim
target/release/fleet-sim --agents 50 --agents 1000     # updates BENCHMARKS.md
```

### Build tips

- `--release` (fat LTO, one codegen unit) is for shipping. Use `perf` locally.
- sccache: set `[build] rustc-wrapper = "sccache"` in your user-level
  `~/.cargo/config.toml` (it also caches DuckDB's C++, D-211), **never** in the repo's `src/forge/.cargo/config.toml`, where it
  breaks CI and `cross`. `python3 scripts/dev/build_env.py` reports your setup.
- Reclaim disk with `python3 scripts/dev/build_env.py --sweep` before `cargo clean`.
- On Windows, build on the Windows filesystem, not through WSL on `/mnt/<drive>`.
  `src/forge/.cargo/config.toml` links with `rust-lld.exe`. If a link error looks
  linker-specific, set `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=link.exe`,
  as the release workflow does.
- Developer scripts are Python 3 using only the standard library. `install.ps1`
  and the catalog recipes stay PowerShell because they run on Windows nodes.

## Architecture rules (enforced in review)

1. **Dependencies point inward.** Services depend on `forge-core` ports, never
   on `forge-store` or other adapters. Concrete types are wired only in
   `src/forge/crates/apps/forge-server/src/state.rs`.
   - **Feature logic lives in a service crate**, not in `forge-server`. The
     server crate holds HTTP handlers, the agent hub, configuration, start-up
     and wiring. `ARCHITECTURE.md` section 7 has the target crate map.
   - A new product area starts as a crate under `crates/services/`. A new
     use case in an existing area goes into that area's crate once it exists.
   - The refactor that moves existing `forge-server` modules out is paused
     (`design/plans/refactor-plan.md`). Don't move them in passing, and don't
     add new business logic to the ones still in `forge-server`.
2. **Authorize where it takes effect:** in the API handler (`Caller::authorize`),
   the job runner (every step), the agent hub, the agent and the plugin host.
   Never rely on the UI.
3. **Audit every mutation**, including denials, with `Caller::audit` or `AuditRecorder`.
4. **Extend, don't modify.**
   - New job kinds implement `JobHandler`.
   - New actions go into `forge_core::Action` *and* the Cedar schema.
   - New host functions go into the WIT, `forge_sdk::host_functions`, the
     runner linker and `ForgeHostFunctions`.
5. **Portable SQL.**
   - Use `TEXT`/`BIGINT` only, `$n` placeholders, timestamps in epoch ms and
     flags as 0/1.
   - `0001_initial.sql` is the baseline. Add every change as a new migration
     after it, and never edit a released one.
6. **Steps are idempotent.** A job step may run twice after a crash.
7. **No new product areas unless asked.** Features on the roadmap that are not
   built yet (backups, database management, scheduled automation and the
   like) wait for a request. Design the extension points only.

## Security rules

- No secrets in URLs, logs or the browser. Request logs record paths only.
- Store only hashes of tokens. Compare secrets with `forge_secrets::crypto::constant_time_eq`.
- Use one crypto provider, `ring`. **No OpenSSL.**
- `unsafe` is denied workspace-wide. The Windows SCM module is the documented exception.
- No `unwrap()`/`expect()` outside tests.
- Never commit real hostnames, IPs, usernames or keys. Lab machines are
  `lab-a` … `lab-z`. Examples use placeholders (`<node-name>`) or RFC 5737
  addresses (`192.0.2.x`).
- Report vulnerabilities privately (see `SECURITY.md`), never in a public issue.

## Rust code quality

These rules apply to new and changed code. Known debt is listed in
`design/plans/code-quality.md`, and `design/plans/refactor-plan.md` sets the
order it is paid down in. The refactor is paused, so the plan's unfinished
steps wait. Do not add to the debt, and do not start a clean-up unless
asked.

### Shape of a feature

Every feature has the same four parts. `forge-files` is the model.

| Part | Where | What it does |
| --- | --- | --- |
| Types and ports | `forge-core` | Typed ids, serde enums and structs, and the traits (ports) the feature needs from storage, nodes or other engines. No I/O |
| Service | `crates/services/<area>` | A struct that holds `Arc<dyn Port>` fields. One public method per use case, returning `DomainResult`. All business rules, multi-step writes and reconcilers |
| Adapter | `crates/adapters/*` | Implements the ports (`forge-store` for SQL). No business rules |
| Handler | `forge-server/src/api` | Parses the request, authorizes, calls one service method, audits and responds |

Job handlers (`JobHandler`) and background loops belong to the service crate
of their feature. `state.rs` builds the service and hands it the adapters.

### Rules

- **Thin handlers.**
  - An API handler parses, authorizes, calls, audits and responds.
  - Business rules, multi-step writes and reconcilers go in a service type that
    takes ports (`Arc<dyn Port>`) and returns `DomainResult`. `forge-files` is
    the model.
  - New features add no `state.store` calls in handlers and no
    `forge_store::Store` outside `state.rs`.
  - Put no background loops under `api/`. Nothing outside `api/` imports `api/`.
- **Types, not strings.**
  - Use serde enums for actions, ops, statuses, runtimes and OS names, and typed
    structs for specs.
  - Add no new `Json<Value>` or `json!` bodies where a struct fits.
  - Don't serialise-then-patch.
  - Build node commands from typed values.
- **Typed errors.**
  - Add no `Result<_, String>` or `map_err(|e| e.to_string())` in non-trivial code.
  - Don't signal conditions through string prefixes.
- **Never hide a failure.**
  - Don't end a store or decode call with `.unwrap_or_default()` or `.ok()`
    unless a comment says why the default is correct.
  - Handlers propagate with `?`. Background loops log and skip the tick.
- **One definition.**
  - Search before writing a helper (`EntityRef` constructors, `write_private`,
    `sha256_hex`, URL encoding, name validation).
  - Audit action names, error codes, job kinds and settings keys are constants
    defined once.
- **No process-global state.** Per-server state is a field on `Services`.
- **Time comes from the `Clock` port**, never the system clock.
- **No blocking in async.** Run `std::fs` and `std::process` calls in
  `spawn_blocking`, or use the `tokio` equivalents.
- **Lists are bounded and batched.** List endpoints take a clamped limit. Use
  `can_many` and batch store methods.
- **Multi-step writes are atomic or compensate explicitly.** A comment says which.
- **Small functions and parameter structs.**
  - No `#[allow(clippy::too_many_arguments)]`.
  - Avoid two or more `bool` parameters.
- **Small files, one purpose each.**
  - A new source file stays under 500 lines, not counting tests. Tests go in a
    sibling `tests.rs` or the crate's `tests/` folder.
  - A module that needs more becomes a folder with one file per use case and a
    short `mod.rs` that only declares and re-exports.
  - Don't add to a file that is already over the limit. Split it first, in its
    own commit that only moves code.
- **Every `#[allow(..)]` has a reason:** `#[allow(clippy::x, reason = "...")]`.
  Clippy enforces it, along with `expect_used`, `fn_params_excessive_bools`,
  `too_many_arguments` and the clock calls listed in `src/forge/clippy.toml`.

### Formatting and blank lines

- `cargo fmt --all` and `cargo clippy ... -D warnings` are clean.
- Group imports: `std`, then external crates, then `crate::`/`super::`, with
  a blank line between groups.
- Public items carry a short, accurate `///` doc comment.
- Inside every fn, method and closure body:
  1. A blank line before a comment that starts a new step, unless it is the
     first line in the block.
  2. A blank line before and after `if`, `if let`, `match`, `for`, `while`,
     `loop` and `let … else` blocks (and `let x = match …`), unless first or
     last in the block.
  3. A blank line before `return`, `break` or `continue` when statements
     precede them.
  4. One blank line between logical groups such as setup, work and result.
  5. Never a blank line right after `{` or right before `}`.
  6. Never more than one consecutive blank line.
  7. Tightly coupled lines, such as a `let` immediately checked by the next
     `if`, may stay adjacent.

`python3 scripts/dev/style_check.py --check` checks rules 1 to 4; `--fix`
inserts the missing lines (run `cargo fmt` first). Reference:

```rust
pub fn process_orders(orders: &[Order], limit: usize) -> Result<Summary, Error> {
    let mut total = 0;
    let mut skipped = Vec::new();

    // Bail out early on empty input
    if orders.is_empty() {
        return Err(Error::NoOrders);
    }

    for order in orders.iter().take(limit) {
        // Skip cancelled orders but keep track of them
        if order.is_cancelled() {
            skipped.push(order.id);
            continue;
        }

        let amount = order.amount()?;
        total += amount;

        match order.priority {
            Priority::High => notify(order)?,
            Priority::Normal => {}
        }
    }

    // Build the final summary
    let summary = Summary::new(total, skipped);

    Ok(summary)
}
```

## Dependencies

- Only MIT, Apache-2.0, BSD and the permissive equivalents in `src/forge/deny.toml` are
  allowed.
- **Ask a maintainer first** before adding a dependency that:
  - has another license;
  - adds more than 5 MB to the agent;
  - pulls in OpenSSL.

  Record each such decision in `DECISIONS.md`.
- Keep the tree small:
  - Reuse what is already in `Cargo.lock`.
  - Turn off unused default features.
  - Never add a second major version of a crate (`cargo tree -d` lists them).

## Workflow

- There are two long-lived branches:
  - `develop` takes all work. Fork `orbyntech/forge`, clone your fork, and
    branch from `upstream/develop` (`feat/…`, `fix/…`, `docs/…`, `chore/…`).
    Open a PR into `develop`; it is squash-merged.
  - `master` (the default) is the released line. It changes only when
    `develop` is merged into it through one pull request; the maintainer
    merges it.
  - CI runs, in full, on every PR into either branch and every push to them.
  - Releases are tags on `master`; a tag runs the release pipeline. Only
    the maintainer cuts a release.
  - **Every new tag needs release notes.** Before tagging, write
    `scripts/packaging/release-notes/<tag>.md` in the version bump PR: one or
    two sentences on what the release is for, then short lists under `## New`,
    `## Improved`, `## Fixed` and `## Before you update` (leave out empty
    ones). Cover everything merged since the last tag, in words an operator
    understands, and never describe a security gap that is still open. GitHub
    and **Settings → Updates** in the console show them; the release workflow
    refuses to publish a stable tag without the file.
- Work in that one clone. Don't create git worktrees or sibling copies.
- Make small commits with imperative subjects.
- Keep `DECISIONS.md` current for significant choices.
  - Add an entry with the next number: **Status**, **Decision**, **Why** and
    optional **Notes**, about 100 words in all. Long background, measurements
    and rejected options go in the pull request or a file under `design/`.
  - Never renumber or delete an entry: code comments cite the numbers. When a
    decision changes, add a new entry and set the old one's status to
    `Amended by D-NNN` or `Superseded by D-NNN`.
  - `design/decisions/archive-2026-12.md` holds the full original text of
    D-001 to D-206. Read it when a short entry is not enough; don't edit it.
- Tests poll with deadlines, never fixed sleeps. Use real SQLite in `tempfile` dirs.
- A change is not done until the docs describe it (see `docs/CLAUDE.md`). Also
  keep these current:
  - `README.md`: feature table, quick start, layout, benchmark figures.
  - `ARCHITECTURE.md` and `design/branding/forge-architecture.svg` when components,
    trust boundaries or flows change.
  - `docs/src/content/docs/reference/rest-api.md` for every endpoint change.

## Subagents

Definitions live in `.claude/agents/` and are loaded automatically:
- `rust-architect` and `system-architect` for design;
- `security-reviewer`;
- `cedar-policy-author`;
- `test-engineer`;
- `ui-engineer`;
- `docs-writer`;
- `ci-engineer`;
- `dependency-auditor`;
- `lab-operator`.

Add new ones there.
