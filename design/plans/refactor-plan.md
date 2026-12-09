# Refactor plan: code quality, crate structure and build speed

> **Paused on 2026-12-09.** The refactor stopped before the plan was
> finished. The Status table at the end says which steps are done and marks
> the rest "Stopped here", each with one line on what is left. Open questions
> stay in `refactor-parked.md`. `forge-server` still holds the areas that did
> not move (workloads, part of nodes); new work must not add to them.

This is the ordered plan for bringing the Orbyn Forge code base into the shape
its own rules describe. It covers three things:

1. **Code quality:** small files, thin handlers, types instead of strings,
   typed errors.
2. **Crate structure:** feature logic out of `forge-server` and into service
   crates, so the compiler enforces the layering.
3. **Build and pipeline speed:** local builds, pull-request checks and
   releases.

Nothing in this plan changes what Forge does for its users. The REST API, the
wire protocol, the database schema, the CLI output and the release packages
stay as they are unless a step says otherwise.

Read `CLAUDE.md` and `ARCHITECTURE.md` (section 7) before starting a step.
[`code-quality.md`](code-quality.md) holds the evidence and the fix for each
item this plan refers to by ID (`A1`, `R4`, `U2` and so on).

## How to use this plan

1. Take the first step whose status is **Open** and whose dependencies are
   **Done**. The [order](#order-of-work) section says what can run side by
   side.
2. One step is one pull request, or a short series when the step says so.
   Branch from `upstream/master` as `chore/<step-id>-<short-name>`.
3. Follow the [rules for every step](#rules-for-every-step).
4. In the same pull request, set the step's status in the
   [status table](#status) and update the documents the step names.

## Rules for every step

- **No behaviour change.** A refactor pull request moves or reshapes code. A
  bug found on the way gets its own pull request first.
- **Moves and edits are separate commits.** A commit that moves code changes
  nothing else, so the reviewer can check it by diffing the moved text.
- **The gate passes.** Run the commands in `CLAUDE.md` before pushing. A step
  that touches only one crate may iterate with `cargo check -p` and
  `cargo test -p`, but the workspace gate runs before the push.
- **Tests stay.** A step does not delete or weaken a test. Tests move with the
  code they cover.
- **The debt count only goes down.** Once step P2 is in, CI refuses a change
  that raises a count. A step that lowers a count commits the new baseline.
- **Documents move with the code.** Update `ARCHITECTURE.md` when a crate is
  added or a module changes crates, `DECISIONS.md` for a choice not already
  recorded, and `code-quality.md` when an item is finished.
- **No new dependency** without the check `CLAUDE.md` asks for.

## Baseline

Measured on `master` at `5cc379c` on 2026-12-03. The counts are search matches
in `src/forge/crates`, inline test modules included, and nobody has inspected
each hit. Step P2 turns them into a script so they can be repeated exactly.

| Measure | Value | Search |
| --- | --- | --- |
| `state.store` in API handlers | 493 in 51 files | `state\.store` under `forge-server/src/api` |
| `Result<_, String>` | about 555 | `Result<[^>]*, *String>` |
| `json!` bodies | about 2,360 | `json!\(` |
| `Json<Value>` | about 158 | `Json<(serde_json::)?Value>` |
| `.unwrap_or_default()` | about 795 | `unwrap_or_default\(\)` |
| `map_err(\|e\| e.to_string())` | about 188 | |
| Direct clock calls | about 228 | `SystemTime::now\|Utc::now\|Instant::now` |
| `too_many_arguments` allows | 13 | |
| `#[allow(` | about 225 | |
| Source files over 60 KB | 13 | |
| Public fields on `Services` | about 70 | `state.rs` |
| Packages in `Cargo.lock` | 748 | |

Step P2 made these counts repeatable: `scripts/dev/debt_check.py` counts them
per crate, without test code (`tests/`, `tests.rs`, inline `#[cfg(test)]`
modules) or comments, and CI compares them with
`scripts/dev/debt_baseline.json`. That baseline, at `360609f`, is the one
later stages are judged against:

| Measure (`debt_check.py` name) | Count |
| --- | --- |
| `state.store` in API handlers (`state_store_in_api`) | 503 |
| `Result<_, String>` (`result_string`) | 547 |
| `json!` (`json_macro`) | 1,578 |
| `Json<Value>` (`json_value`) | 158 |
| `.unwrap_or_default()` (`unwrap_or_default`) | 718 |
| `map_err(\|e\| e.to_string())` (`map_err_to_string`) | 188 |
| Direct clock calls (`system_clock`) | 176 |
| `too_many_arguments` allows (`too_many_arguments`) | 13 |
| `#[allow(` and `#![allow(` (`allow_attributes`) | 79 |
| Files over 500 lines, tests excluded (`files_over_limit`) | 120 |
| Public fields on `Services` (`services_pub_fields`) | 72 |

| Crate | Rust source |
| --- | --- |
| `forge-server` | 3.5 MB, 246 files |
| `forge-agent` | 1.4 MB, 68 files |
| `forge-cli` | 0.9 MB, 44 files |
| `forge-catalog` | 0.8 MB, 32 files |
| `forge-core` | 0.5 MB, 34 files |

| Pipeline | Recent duration |
| --- | --- |
| CI on pull requests and `master` | 7 to 10 min with a warm cache |
| Docs | 1 to 2 min |
| Release (tag) | 26 to 31 min |
| Prebuilt DuckDB (on `master`) | 31 to 50 min |

The v0.0.3-rc-04 release build for `x86_64-unknown-linux-musl` took 29
minutes: 43 seconds to restore the prebuilt dependencies, 20.5 minutes to
build the server, agent and worker (only workspace crates compile, with fat
LTO), and 7.5 minutes to build the CLI, which recompiles about 100
dependencies that are not in the prebuilt artifact.

### Build timings

Step P1, measured on `master` at `360609f` on 2026-12-03 with rustc 1.100.0:
`cargo build --workspace --timings` into an empty target directory, no
sccache, on a 16-thread Xeon E5-2620 v2 with 62 GiB of memory. Other work ran
on the machine during the `dev` build, so treat it as within a minute or so.

| Profile | Wall time | Units | Critical path |
| --- | --- | --- | --- |
| `dev` | 12 min 30 s | 847 | `libduckdb-sys` build script (636 s), `duckdb`, `forge-analytics-duckdb`, `forge-analytics-worker`; ends at 750 s |
| `perf` (thin LTO, 16 codegen units) | 20 min 23 s | 939 | The same DuckDB chain (1,017 s for the build script); ends at 1,223 s |

The ten slowest units. A unit is one crate target; the `perf` binaries
include their link-time optimisation:

| # | `dev` | Time | `perf` | Time |
| --- | --- | --- | --- | --- |
| 1 | `libduckdb-sys` build script | 636 s | `libduckdb-sys` build script | 1,017 s |
| 2 | `forge-server` library | 527 s | `forge-cli` binary | 699 s |
| 3 | `forge-agent` library | 119 s | `forge-server` library | 685 s |
| 4 | `cranelift-codegen` | 109 s | `forge-agent-helper` binary | 567 s |
| 5 | `forge-cli` binary | 103 s | `fleet-sim` binary | 422 s |
| 6 | `cedar-policy-core` | 91 s | `forge-agent` binary | 373 s |
| 7 | `wasmtime` | 46 s | `forge-plugin-runner` binary | 287 s |
| 8 | `forge-catalog` | 44 s | `forge-server` binary | 162 s |
| 9 | `forge-store` | 42 s | `libsqlite3-sys` build script | 159 s |
| 10 | `cranelift-assembler-x64` | 36 s | `cedar-policy-core` | 139 s |

The DuckDB chain decides the wall time, but `forge-server` is close behind:
its binary is done 17 s (`dev`) and 35 s (`perf`) before the analytics
worker. The library runs from 194 s to 721 s in `dev`, and from 341 s to
1,026 s plus 162 s for the binary in `perf`. Taking DuckDB out (B3) saves
little wall time until `forge-server` gets faster too. In `perf`, five
binaries spend five to twelve minutes each in thin LTO.

**CI with a cold cache.** The last **Rust (Linux)** job without a cache
(`rust-cache`: "No cache found") is run 46147258748, a push to `master` at
`a4fb079` on 2026-11-28:

| Step | Cold (2026-11-28) | Warm (run 47062391104, 2026-12-03) |
| --- | --- | --- |
| Clippy | 11 min 3 s | 1 min 4 s |
| Build agent and worker binaries | 8 min 54 s | 27 s |
| Test | 7 min 46 s | 6 min 22 s |
| **Rust (Linux) job** | **28 min 25 s** | **8 min 56 s** |
| Whole CI run | 28 min 45 s | 9 min 0 s |

In the cold run the other jobs ran alongside: **cargo deny + cargo audit**
4 min 6 s, **Store on PostgreSQL** 3 min 45 s, **UI and docs** 31 s.

## The target in short

`CLAUDE.md` ("Shape of a feature") and `ARCHITECTURE.md` section 7 are the
reference. In one paragraph: a feature is types and ports in `forge-core`, a
service struct in a crate under `crates/services/` that holds `Arc<dyn Port>`
fields and returns `DomainResult`, adapters that implement the ports, and an
Axum handler that parses, authorizes, calls one service method, audits and
responds. `forge-server` keeps the API, the agent hub, configuration,
start-up and the composition root. Files stay under 500 lines.

## Steps

Each step has an ID. **P** is preparation, **B** is build and pipelines, **C**
is code quality, **S** is crate structure, **U** is the web console. Sizes
are rough: **S** is one small pull request, **M** is one large or a few small
ones, **L** is a series over weeks.

### P. Preparation

#### P1. Record build timings (S)

- **Work:** run `cargo build --timings` for a clean `dev` build and a clean
  `perf` build of the workspace, and save the per-crate table. Note the job
  times of one CI run with a cold cache.
- **Output:** a "Build timings" table appended to this file's baseline.
- **Done when:** the ten slowest crates and the cold-cache CI time are
  written down.
- **Why first:** steps B3, B5 and B6 are judged against these numbers.

#### P2. Debt guardrail (M)

- **Work:** add `scripts/dev/debt_check.py` (standard library only). It counts
  the patterns in the baseline table per crate, plus files over the size
  limit, and compares them with a committed baseline file. `--check` fails
  when any count is higher; `--update` rewrites the baseline. Add it to CI
  and to the gate in `CLAUDE.md`.
- **Done when:** a pull request that adds a `Result<_, String>` or a
  `state.store` call in a handler fails CI.
- **Covers:** part of R8.

#### P3. Lints match the rules (M)

- **Work:** turn the `CLAUDE.md` rules that Clippy can check into workspace
  lints: `expect_used`, `too_many_arguments`, `fn_params_excessive_bools`,
  `allow_attributes_without_reason`, and a `disallowed-methods` list in
  `clippy.toml` for the system clock outside the `Clock` adapter. Crates that
  cannot pass yet get a crate-level `#![allow(..)]` with a reason that names
  the step which removes it.
- **Done when:** `cargo lint` is clean, and every crate-level allow names its
  step.
- **Covers:** R8.

#### P4. Refresh the work list (S)

- **Work:** re-run every search in `code-quality.md`, correct the counts and
  line references, and mark anything already fixed.
- **Done when:** each item's evidence matches `master`.

#### P5. Bring `ARCHITECTURE.md` section 5 up to date (S)

- **Work:** section 5 lists extension points "for later phases" that have
  since been built (terminals, deployments, containers, DNS). Rewrite it
  against `design/plans/inital_plan.md` and the roadmap so it lists only what
  is still ahead.
- **Done when:** no row describes a built feature as future work.

### B. Build and pipelines

These steps touch CI, scripts and `Cargo.toml` only, so they run alongside
everything else.

#### B1. Prebuild the CLI's dependencies (S)

- **Work:** `duckdb-prebuilt.yml` builds the release dependencies of the
  server, agent and worker. Add the CLI's cargo invocation to it, with the
  same flags `release.yml` uses, so the artifact also holds the CLI's
  dependency builds.
- **Done when:** a release log shows the CLI build compiling workspace crates
  only.
- **Expect:** most of the 7.5-minute CLI build removed. Measure before
  claiming a figure.
- **Record:** an amendment to D-166.
- **Verified** in release dry run 47089016337 (manual run, publish off, on
  `master` after #115). The artifact was restored, and both cargo commands
  compiled forge-* crates only:

  | Target | Server, agent and services | CLI |
  | --- | --- | --- |
  | `x86_64-unknown-linux-musl` | 15 min 21 s | 3 min 52 s |
  | `aarch64-unknown-linux-musl` | 17 min 36 s | 5 min 16 s |

  The x86_64 CLI build took 7.5 minutes before. The whole run took 25 min
  30 s; the v0.0.3-rc-05 release took 27 min 11 s.

#### B2. Build release binaries in parallel (M)

- **Work:** split the Linux build into jobs per binary group (server, agent
  and worker, CLI) that each restore the prebuilt artifact. Collect the
  binaries in the packaging job.
- **Check first:** each job downloads the 2.5 GB artifact, about 40 seconds.
  Feature unification must stay as it is today: the binaries built together
  now must be built together after the split, or their features change.
- **Done when:** the release wall-clock time is below the baseline and the
  packages are byte-comparable in content (same files, same versions).
- **Checked without a release** (dry run 47095308268, publish off, on the
  branch): 20 min 31 s wall clock, against 27 min 11 s for v0.0.3-rc-05 and
  25 min 30 s for a dry run of `master` after B1. The same 22 assets, the same
  file lists in both Linux packages, and both CLI jobs compiled forge-*
  crates only. Confirm on the next release.

#### B3. DuckDB without compiling it, outside releases (M)

- **Problem:** `libduckdb-sys` with the `bundled` feature compiles 2,129 C++
  files. Releases skip that through the prebuilt artifact; local builds and
  pull-request checks do not, and each cargo profile compiles its own copy.
- **Option 1 (preferred):** make `bundled` a feature that only release builds
  enable. Other builds link a prebuilt `libduckdb` of the same version.
- **Option 2 (fallback):** keep `bundled` everywhere and route the C++
  compile through `sccache`, so profiles and CI runs share one compile.
- **Check first, for option 1:** that `libduckdb-sys` 1.20001 links an
  external library through its documented environment variables, and that
  the official prebuilt library contains the JSON extension Forge enables.
  If either fails, take option 2.
- **Done when:** a clean `cargo test -p forge-analytics-duckdb` on a machine
  that has never built DuckDB does not compile C++, and the release build is
  unchanged.
- **Record:** a new decision that amends D-143 and D-166.
- **Outcome (option 2, D-211):** both checks passed, but the official
  linux-amd64 library needs an x86-64-v3 CPU (it fails with "Illegal
  instruction" on the P1 machine) and linking it needs new build crates, so
  the maintainer chose sccache. "Done when" for option 2: a clean build with a
  warm cache compiles no C++. Measured on the P1 machine,
  `cargo test -p forge-analytics-duckdb --no-run` into an empty target
  directory: 476 s cold, 83 s warm, with 316 of 316 C/C++ compiles from the
  cache. CI's Linux jobs send C/C++ to sccache with the Actions cache.

#### B4. `cargo deny` no longer breaks unrelated pull requests (S)

- **Problem:** a yanked crate or a new advisory fails every open pull
  request, whatever it changes.
- **Work:** run `cargo deny check` and `cargo audit` on a daily schedule
  against `master`, and on pull requests only when `Cargo.lock`,
  `Cargo.toml` or `deny.toml` changes.
- **Done when:** a pull request that touches no dependency file skips the
  job, and the scheduled run reports failures.

#### B5. Smaller dependency tree (M)

- **Work:** sort the output of `cargo tree -d` into real duplicate versions
  and repeated listings. For each real duplicate, find the dependency that
  pins the old version and update or replace it. Use the P1 timings to pick
  default features worth switching off, starting with `wasmtime`.
- **Done when:** the number of real duplicates and the clean build time are
  both below the baseline, and both figures are in this file.
- **Result (2026-12-04):** `cargo tree -d` for `x86_64-unknown-linux-gnu`
  (normal and build edges) lists 37 crates built in two or more versions; the
  other entries are one version listed under several feature sets. The agent
  now uses zbus 5, the version `keyring` already pulls in, which removes
  `zbus` and `zbus_macros`: **35**. The other 35 are pinned by crates already
  on their latest release (`openidconnect`/`oauth2`, `wasmtime`, `russh`,
  `arrow`, `cedar-policy`, `x509-parser`, `axum`); `sqlx` 0.9 was tried and
  leaves the count at 37. Clean builds, measured like P1 (empty target
  directory, no sccache, same machine):

  | Build | Wall time | Units |
  | --- | --- | --- |
  | `dev`, P1 baseline | 12 min 30 s | 847 |
  | `dev`, `develop` before this change | 10 min 33 s | 847 |
  | `dev`, with this change | 10 min 27 s | 842 |
  | `perf`, P1 baseline | 20 min 23 s | 939 |
  | `perf`, with this change | 20 min 08 s | 934 |

  Both are below the baseline, but this change saves only about 6 s in
  `dev`, within run-to-run noise; most of the `dev` gap is P1's busy machine
  and the work merged since. No default features were switched off: the
  P1 table shows `wasmtime` and `cranelift` off the critical path, which the
  DuckDB chain and `forge-server` decide.

#### B6. Decide on thin LTO for releases (S)

- **Work:** D-166 found no gain from thin LTO, when DuckDB dominated the
  build. With DuckDB prebuilt, LTO is the critical path. Build one release
  with `lto = "thin"` on a branch and compare build time, binary sizes and
  the `fleet-sim` figures.
- **Done when:** the numbers are in a decision entry and the maintainer has
  chosen.
- **Result (2026-12-04, D-212):** one clean build of each at `1f3c051`:
  `cargo build --release` of `forge-server`, `forge-agent`,
  `forge-plugin-runner`, `forge-analytics-worker` and `fleet-sim`, empty
  target directory, no sccache, same machine as P1. Thin LTO was set with
  `CARGO_PROFILE_RELEASE_LTO=thin`; nothing else changed.

  | | Fat (current) | Thin | Change |
  | --- | --- | --- | --- |
  | Build time | 31 min 20 s | 26 min 49 s | −14 % |
  | `forge-server` | 49.3 MB | 51.4 MB | +4.2 % |
  | `forge-agent` | 10.6 MB | 11.0 MB | +4.6 % |
  | `forge-agent-helper` | 11.0 MB | 11.8 MB | +6.7 % |
  | `forge-plugin-runner` | 11.8 MB | 12.6 MB | +7.0 % |
  | `forge-analytics-worker` | 60.7 MB | 61.1 MB | +0.7 % |

  `fleet-sim` fails at 50 agents: the server allows 20 enrollments a minute
  per address (`ENROLL_PER_MINUTE`), and every simulated agent comes from
  127.0.0.1. With 20 agents, one run each:

  | | Fat | Thin |
  | --- | --- | --- |
  | All online | 4.4 s | 3.4 s |
  | Control plane RSS avg / max | 46.2 / 47.6 MB | 44.0 / 45.2 MB |
  | Control plane CPU, idle | 4.4 % | 1.2 % |
  | API p50 / p99 | 14.4 / 19.8 ms | 14.3 / 18.0 ms |
  | Reconnect storm | 2.8 s | 2.1 s |

  One run of 20 agents cannot show a runtime difference either way; it shows
  no regression. The release pipeline builds more targets than this, so its
  saving would differ.
- **Decision (2026-12-04):** keep fat LTO. The runtime evidence covers 20
  agents only; revisit once `fleet-sim` can run 50 and 1,000 agents again.

### C. Code quality

#### C1. Make `forge-files` the model (M)

- **Work:** `forge-files` is named as the model in `CLAUDE.md`, but its
  `lib.rs` is 55 KB. Split it into a folder per use case, under the file
  limit, with tests beside the code. No logic change.
- **Done when:** no file in the crate is over 500 lines without tests, and
  `CLAUDE.md` can point at it without a caveat.

#### C2. Split the oversized files (L, one pull request per file or crate)

- **Work:** turn each file into a module folder with one file per command,
  use case or section. Moves only.
- **Order:** files that change most often first.

| File | Size |
| --- | --- |
| `forge-agent/src/apps.rs` | 85 KB |
| `forge-cli/src/admincmd.rs` | 84 KB |
| `forge-catalog/src/sites.rs` | 80 KB |
| `forge-cli/src/rescmd.rs` | 79 KB |
| `forge-cli/src/notifycmd.rs` | 78 KB |
| `forge-alerts/src/notify.rs` | 76 KB |
| `forge-catalog/src/stacks.rs` | 71 KB |
| `forge-catalog/src/compose_native.rs` | 68 KB |
| `forge-agent/src/health.rs` | 66 KB |
| `forge-agent/src/health_exec.rs` | 63 KB |
| `forge-agent/src/self_update.rs` | 62 KB |
| `forge-catalog/src/apps.rs` | 61 KB |
| `forge-server/tests/it/api_authz.rs` | 65 KB |

- **Then:** the `forge-server` files between 40 and 55 KB (`config.rs`,
  `names.rs`, `api/tunnels.rs`, `api/terminal.rs`, `jobs/app.rs`,
  `agent_keys.rs`, `reconcile.rs`, `api/sites.rs`, `api/files.rs`,
  `api/services.rs`, `api/stacks.rs`, `api/mcp.rs`, `main.rs`). Files that an
  S step is about to move are split as part of that step instead.
- **Done when:** the files in the table and the `forge-server` list are
  split, except those an S step moves, and every file still over the limit
  has an owning step. Done (#131–#155): the count fell from 115 to 95, and
  the 95 are each assigned to a later step in the table below (S5–S17, or a
  later C2 pass for the 19 with no S step). The count reaches zero as those
  steps land.
- **Covers:** R5 in part.
- **Status (Dec 2026):** the table and the `forge-server` list above are
  done (#131–#154), except `names.rs`, `agent_keys.rs`, `reconcile.rs` and
  `jobs/app.rs`, which S9–S12 move. 95 files are still over the limit.
  The step that owns each group:

  | Files | Count | Owner |
  | --- | --- | --- |
  | `forge-server` feature modules (`api/*`, `jobs/*`, `names.rs`, `agent_keys.rs`, `reconcile.rs`, `stacks.rs`, `swarm*.rs`, `service_files.rs`, `tag_watch.rs`, `captcha.rs` and the like) | 32 | S5–S12, split as each area moves |
  | `forge-catalog` | 9 | S13 |
  | `forge-agent` | 14 | S14 |
  | `forge-cli` | 12 | S15 |
  | `forge-file-gateway` | 2 | S16 |
  | `forge-core` (`files.rs`, `ports.rs`, `model.rs` and four more) | 7 | S17 |
  | No S step: `forge-server` `state.rs`, `api/mod.rs`, `install/mod.rs`, `build_routes.rs`; `forge-store` (3), `forge-analytics*` (5), `forge-alerts` (2), `forge-identity`, `forge-authz`, `forge-proto`, `forge-rules` | 19 | a later C2 pass |

#### C3. Cheap, high-value fixes (M, one pull request per item)

- **R4:** stop hiding store and decode failures behind defaults.
- **R6:** one definition of each copied helper (`EntityRef` constructors
  first).
- **R10:** audit action names and error codes as constants.
- **R11:** fix the test that asserts against a route that does not exist;
  secret-bearing answers are never compressed, and one-time secrets stay
  replayable, sealed, for their owner (D-074).
- **R13:** the low-impact Rust items.
- **Done when:** the five items are **Done** in `code-quality.md`.

#### C4. Types instead of strings and raw JSON (L, one pull request per item and crate)

- **R2 and A4:** serde enums for actions, ops, statuses, runtimes and OS
  names.
- **R1:** a `thiserror` enum per crate in the agent and the catalog.
- **A2:** `agent.command` as a typed command enum instead of a JSON pipeline.
- **R3:** typed request and response structs in the API and the CLI.
- **Done when:** the `Result<_, String>`, `json!` and `Json<Value>` counts are
  at the level the remaining justified uses explain, and each of those has a
  comment.
- **Note:** A2 and R3 change types on the wire boundary. The serialised form
  must stay identical; add a test that pins it before changing the type.

#### C5. The remaining items (L)

- **A3:** process-global state becomes fields on `Services` (in the agent, on `Agent`).
- **Clock:** every time read goes through the `Clock` port.
- **R7:** no blocking I/O in async functions.
- **R9:** tests poll with deadlines; shared test helpers.
- **R12:** batch store and authorize calls in list endpoints.
- **A5 to A10:** port gaps, the two grant models, the settings registry,
  pagination, PostgreSQL tests in CI, the smaller structural items.
- **R5:** long functions and parameter lists that are left after C2.
- **Done when:** every A and R item in `code-quality.md` is **Done**, and the
  crate-level allows from P3 are gone.

### S. Crate structure

`ARCHITECTURE.md` section 7 has the target map. The S steps build three
enablers, then extract one product area at a time.

#### S1. Confirm the crate map (S)

- **Work:** commit the reference-count check used to draw the map as
  `scripts/dev/crate_map.py`, re-run it, and settle the one open boundary:
  `forge-workloads` and `forge-stacks` reference each other in about 15
  places. Either move the shared types into `forge-core` or make them one
  crate.
- **Done when:** the map in `ARCHITECTURE.md` has no "to be resolved" note,
  and D-208 is updated if the map changed.
- **Re-run (2026-12-05, `019d02d`):** `crate_map.py` counts 63 references
  between the groups (the map said fewer than 45) and 27 between
  `forge-workloads` and `forge-stacks` (it said 15): 16 from workloads to
  stacks, 11 back. They fall into five seams: node and fabric helpers that
  live in `stacks.rs` (`bind_roots`, the mesh decision, `open_env`; 10),
  image pinning in `tag_watch` (5), `SwarmService` and the Swarm jobs (8),
  the port-conflict check in `service_ports` that plans every stack (4),
  and `RegistryService` (2). `SwarmService` is Swarm cluster membership
  (join, leave, drain, tokens), not Swarm-mode services as first described.
- **Decision (2026-12-06):** two crates, as the working choice (D-208).
  `swarm.rs` and the `swarm.member` job move to `forge-nodes`, which brings
  the count to 24 (13 and 11); the other 63 between groups are unchanged.
  `bind_roots` uses only the `FileRepository` port and moves with it.
  Workloads and stacks reach each other through four ports: image pinning,
  the port-conflict check, registry access and Swarm cluster access.

#### S2. A port for commands to nodes (M)

- **Work:** feature modules call the agent hub's `CommandQueue` directly. Add
  a port in `forge-core` for sending a signed command to a node and awaiting
  its result, implement it on the hub, and change the feature modules to
  take the port.
- **Done when:** no module outside `agent_hub/`, `api/` and `state.rs` names
  `CommandQueue`.
- **Covers:** part of A5.
- **Done (2026-12-06):** #184 added the port, #187 and #189 moved
  `node_rpc`, `file_transport` and the six job handlers, and the last PR
  removed the String `enqueue`. `facts`, `names`, `container_runtime`,
  `health_ingest` and `container_exec` still call the hub through
  `state.hub` without naming `CommandQueue`; they take the port when S4
  gives them their own state.

#### S3. Job handlers register from their feature (M)

- **Work:** job handlers live in `forge-server/src/jobs/` and reach into the
  server's state. Give each handler the ports it needs through its
  constructor, and register handlers in `state.rs` from a list each feature
  exports.
- **Done when:** no handler takes `AppState` or `Services`.
- **Status:** Done without code changes (2026-12-06). After S2, each of the
  15 `JobHandler` types under `jobs/` is built in `state.rs` from ports and
  services passed in its fields. None of them, and none of the services they
  hold, names `AppState`, `Services` or the store. The registration list
  moves with each area instead: step 5 of the
  [procedure](#procedure-for-one-extraction) has each extracted crate export
  its handler list.

#### S4. Per-feature state (M)

- **Work:** split `Services` into one state struct per product area, and let
  each router take the state of its area (Axum `FromRef`). Store access
  stays until S12 (see "Not in this step").
- **Done when:** a handler can only reach the state of its own area.
- **Not in this step:** taking away store access. Each area's state struct
  keeps it until that area is extracted (S5 to S12); S12 ends it.
- **How:** small pull requests, one area or a few at a time, straight into
  `develop`, starting with the sign-in area so S5 has its state first.
- **Covers:** part of A1.

#### S5 to S12. Extract one product area (L each)

Each extraction follows the [procedure](#procedure-for-one-extraction) below.
The order goes from the least coupled area to the most, so the first ones
test the procedure cheaply.

| Step | Area | Result |
| --- | --- | --- |
| S5 | Sign-in | `throttle`, `challenge`, `captcha`, `password_recovery`, `mfa_config`, `access`, `console_access`, `system_email` move into `forge-identity` |
| S6 | Telemetry | new `forge-telemetry` |
| S7 | Remote access | new `forge-remote` |
| S8 | Health and alerting | the health and alert modules move into `forge-health` and `forge-alerts` |
| S9 | Nodes | new `forge-nodes` |
| S10 | Ingress | new `forge-ingress` |
| S11 | Stacks | new `forge-stacks` |
| S12 | Workloads | new `forge-workloads` |

- **S11 also:** once `forge-stacks` stands, check that the four ports
  between it and `forge-workloads` (image pinning, the port-conflict check,
  registry access, Swarm cluster access) are real ports, each with a use
  beyond keeping the two crates apart. If they exist only for that, stop and
  ask the maintainer about one crate.
- **Each also:** the area's state struct from S4 loses its store access
  when the area is extracted.
- **Done when, for each:** the area's handlers contain no `state.store` call,
  the area's state struct holds no store, the new crate does not depend on
  `forge-store`, `axum` or `forge-server`, and the area's tests pass
  unchanged.
- **S12 also done when:** nothing outside `state.rs` reads the store (moved
  here from S4).
- **Covers:** A1.

#### S13. `forge-catalog` joins the domain layer (L)

- **Work:** move the crate from `protocol/` to `domain/` and split it by
  area (catalog and recipes, sites and ingress, stacks and compose, Swarm,
  rollout planning). Where a part is used by one service crate only, move it
  into that crate.
- **Done when:** nothing under `protocol/` holds domain rules.

#### S14. `forge-agent` by node feature (L)

- **Work:** one module folder per node feature (apps, stacks, health, files,
  fabric, updates, telemetry), each built on the typed commands of A2, with a
  typed error per feature.
- **Depends on:** C4 (A2 and R1).

#### S15. `forge-cli` by command group (L)

- **Work:** one module folder per command group on a shared typed API client.
- **Depends on:** C4 (R3).

#### S16. `forge-file-gateway` as a library (S)

- **Work:** move the gateway's library into `crates/services/` and keep a
  thin binary crate under `apps/`, so `forge-server` depends on no other
  application crate.

#### S17. Group `forge-core` by feature (M)

- **Work:** split `ports.rs` and `model.rs` (36 KB each) and `files.rs`
  (57 KB) into per-feature modules. Public paths stay available through
  re-exports until callers are moved.

### U. Web console

The items U1 to U10 in `code-quality.md` (ESLint, tests, the data layer,
oversized components, generated types, loading and error states, hook bugs,
accessibility, duplicated helpers). They are independent of the Rust work.
The current decision is to start them after stage 3 below; see
[open decisions](#open-decisions).

## Procedure for one extraction

Used by S5 to S12. Each numbered item is one commit or one pull request.

1. **Check the boundary.** Run `scripts/dev/crate_map.py` for the area. List
   every reference from the area's modules to the rest of `forge-server`.
2. **Cut the references.** Replace each one with a port, a value passed in,
   or a type moved to `forge-core`. The area still lives in `forge-server`
   and still compiles.
3. **Move the handlers' logic.** For each handler in the area, move
   everything between "authorize" and "audit" into a service method. The
   handler now parses, authorizes, calls, audits and responds.
4. **Create the crate** under `crates/services/` and move the modules, the
   job handlers and their tests. Moves only.
5. **Wire it** in `state.rs`: build the service, pass the adapters, register
   the job handlers and loops. The crate exports its area's job handler list
   (one function that returns the handlers, built from their ports), and
   `state.rs` registers that list instead of each handler by name. Remove the
   area's store access from its S4 state struct.
6. **Tighten.** Remove the crate-level allows the area no longer needs, lower
   the guardrail baseline, and update `ARCHITECTURE.md` section 7 ("Today"
   and the map).

Learned in S5:

- **Step 1:** `crate_map.py` lists a `super::` path inside a module folder
  as a reference to the server; skip those. A check the area runs inside
  another area's handler (S5: the step-up code in node revoke) belongs to
  the area and moves with it.
- **Steps 1 and 5:** store access also hides behind `Deref` to `Platform`
  and behind helpers that take `&Platform`. Step 5 removes the `Deref` and
  gives such helpers the ports they use.
- **Before step 4:** an area whose handlers lack tests for a check gets
  them first, in their own pull request, so the move is proved by tests
  that already passed.
- **Step 4:** moving code between crates may raise the receiving crate's
  debt figures by exactly what the source crate's fall; the pull request
  shows the table. Workspace totals never rise (`debt_check.py`).
- **Pull requests** go into `develop`, not `master`. CI's `cargo deny` job
  runs only when Cargo files change.

## Order of work

Steps inside one stage can run side by side. A stage starts when the stage
before it is done, except where the table says otherwise.

| Stage | Steps | Goal |
| --- | --- | --- |
| 1 | P1, P2, P3, P4, P5 | The debt cannot grow, and the numbers are trustworthy |
| 1, alongside | B1, B4 | Quick pipeline wins that depend on nothing |
| 2 | B2, B3, B5, B6 | Builds and releases are fast |
| 2, alongside | C1, C2, C3 | The model crate is right, files are small, cheap fixes are in |
| 3 | S1, S2, S3, S4, then S5 and S6 | The enablers exist and two extractions have proved the procedure |
| 3, alongside | C4 | Types replace strings and raw JSON |
| 4 | S7 to S12 | `forge-server` holds only server concerns |
| 4, alongside | C5, U | The remaining items, and the console |
| 5 | S13 to S17 | The other large crates follow the same rule |

Feature work continues throughout. The guardrail keeps new code clean, and
no step holds a long-lived branch: each pull request merges to `master` on
its own.

## Risks

| Risk | How the plan handles it |
| --- | --- |
| A move changes behaviour by accident | Move commits change nothing else; the full test suite runs on each |
| Refactor pull requests conflict with feature work | Small pull requests, merged quickly; split a file just before working in it |
| A wire or API type changes shape during C4 | A test pins the serialised form before the type changes |
| A new crate boundary turns out to be wrong | S5 and S6 are the cheapest areas and go first; S1 re-checks the map |
| More crates slow the build | Feature crates build in parallel and are rebuilt less often than one 3.5 MB crate; P1 and B5 measure it |
| The prebuilt DuckDB path differs from the release path | Releases keep `bundled`; CI keeps one job that builds the release configuration |

## Open decisions

| Decision | Options | Needed before |
| --- | --- | --- |
| Web console work | After stage 3 (current choice), or alongside stage 2 | Stage 2 |
| DuckDB outside releases | Cached compile (option 2), chosen; see D-211 | Decided |
| Thin LTO for releases | Keep fat LTO, or switch | B6, after its numbers |
| `forge-workloads` and `forge-stacks` | Decided: two crates through four ports, to be confirmed at S11 (D-208) | S1 |
| Audit throttled refusals | Decided: one audit record when a limiter trips for a caller, none again until its window resets; constant action names, no code or secret in the record; tests for both. Covers the node revoke step-up, `/auth/step-up` and the system-email test send. Its own `fix/` pull request | Done (`OncePerWindow` in `forge-identity`) |

## Status

| Step | Title | Size | Status |
| --- | --- | --- | --- |
| P1 | Record build timings | S | Done |
| P2 | Debt guardrail | M | Done |
| P3 | Lints match the rules | M | Done |
| P4 | Refresh the work list | S | Done |
| P5 | `ARCHITECTURE.md` section 5 | S | Done |
| B1 | Prebuild the CLI's dependencies | S | Done |
| B2 | Parallel release builds | M | Done (verify on the next release) |
| B3 | DuckDB without compiling | M | Done |
| B4 | `cargo deny` scheduling | S | Done |
| B5 | Smaller dependency tree | M | Done |
| B6 | Thin LTO decision | S | Done: keep fat LTO (D-212) |
| C1 | `forge-files` as the model | M | Done |
| C2 | Split the oversized files | L | Done (95 files assigned to later steps) |
| C3 | Cheap fixes | M | Done |
| C4 | Types instead of strings | L | Stopped here: partly done (R1 in the agent, R2 enums with an `Other` fallback, A2 typed `NodeCommand`, R3 shared bodies in `forge-api-types`); left: R1 in forge-catalog (80 `Result<_, String>`), the remaining `Json<Value>`/`json!` views in forge-server, the CLI bodies with typed ids (parked), typed `FabricSpec`/`SiteSpec` (A4) and A2's typed authorization (parked) |
| C5 | Remaining items | L | Stopped here: not started as a step; left: A3 process globals (`facts` address map and others), the clock reads still counted by `system_clock`, R7, R9, R12, A5 to A10, R5 and the crate-level allows from P3 |
| S1 | Confirm the crate map | S | Done: two crates, Swarm membership with `forge-nodes` (D-208) |
| S2 | Node command port | M | Done |
| S3 | Job handler registration | M | Done: held after S2; each extraction exports its handler list |
| S4 | Per-feature state | M | Done: every handler takes its area's state (13 areas); `Platform.store` stays public until S12 |
| S5 | Sign-in into `forge-identity` | L | Done: eight modules moved; the sign-in state holds ports, no store (#212 to #224 and the step 5 and 6 pull requests) |
| S6 | Telemetry into `forge-telemetry` | L | Done: nine modules and `AnalyticsEngine` moved; the telemetry state holds ports and handles, no store (#234 to #237 and the step 6 pull request) |
| S7 | `forge-remote` | L | Done: nine modules moved; the remote-access state holds ports and handles, no store and no `Platform` (S7 steps 3c to 6 on `develop`) |
| S8 | Health and alerting | L | Done: seven modules moved (`health_ingest`, `health_secrets`, `app_health_status`, `measures` to `forge-health`; `alerting`, `notifying`, `notify_mail` to `forge-alerts`), plus the new `health_checks`, `rules` and `alarms` services; the health state holds ports and handles, no store |
| S9 | `forge-nodes` | L | Stopped here: `forge-nodes` holds the nodes modules, the nine node jobs and the services `enrolment`, `revocation`, `commands`, `onboarding`, `clusters`, `packages`, `package_updates`, `agent_updates`, `fabric` (with its reconciler) and `names`; no nodes handler calls the store. Left: the fabric steps of assign, revoke and remove still run in the handlers, `NodesArea` still holds `platform` and its `Deref`, and the `facts` address map is still process-global |
| S10 | `forge-ingress` | L | Done: `endpoints`, `node_addresses`, `routing`, `profiles` (and the DNS health loop), `tls_certificates` and `sites` (and certificate renewal) moved in; `IngressArea` holds the services, a clock and ports, no store and no `Platform` |
| S11 | `forge-stacks` | L | Done: `stacks`, `stack_apply`, `stack_states`, `swarm_stacks` and the jobs `stack`, `stack_rollout`, `swarm_stack` moved in, registered through `jobs::handlers`; `StacksArea` holds ports, a clock and the job engine, no store and no `Platform`. `stack_tag_watch`, `swarm_service` and `swarm_rollout` move with workloads in S12. Of the four D-208 ports only registry access is a port (`RegistryAccess`); image pinning is a `forge-core` function, Swarm cluster access is `forge-nodes`, and the port-conflict check (`service_ports` calling `stacks::plan`) gets its port in S12 |
| S12 | `forge-workloads` | L | Stopped here: the stack planning helpers moved to `forge_nodes::mesh`, a `StackPlans` port cuts workloads off from stack planning, and the tag watches run on ports; left: pin the workloads handlers, give `api/services` (33 store calls), `deployments` (16), `service_ports` and `containers` services, create `forge-workloads` and move the modules and jobs in, then drop `Platform.store` |
| S13 | `forge-catalog` to the domain layer | L | Stopped here: not started; left: move `forge-catalog` into the domain layer as the plan describes |
| S14 | `forge-agent` by feature | L | Done: one folder per node feature (apps, stacks, health, files, fabric, updates, telemetry; core and remote access at the root), no file over 500 lines, and a typed error per feature (`AppsError`, `StacksError`, `HealthError`, `FilesError`, `FabricError`, `UpdatesError`, `TelemetryError`) that maps to the same `AgentError` kind and text. `FilesError` groups its conditions in `OpError`, `BackendError` and `AppWorkerError`; its `Agent` passthrough now carries only errors from other features (Docker, app accounts and stores) |
| S15 | `forge-cli` by command group | L | Done: one module per top-level command under `commands/` (a folder when it has more than one file), shared lookups and helpers in `support/`; the grab-bag modules (`cmds`, `admincmd`, `rescmd`, `containercmd`, `profilescmd`) are gone; request bodies are `forge-api-types` structs sent through `Api::send_json`/`post_json`/`put_json`; no file over 500 lines |
| S16 | `forge-file-gateway` as a library | S | Stopped here: not started; left: turn `forge-file-gateway` into a library the server embeds |
| S17 | Group `forge-core` by feature | M | Stopped here: not started; left: group `forge-core` modules by feature |
| U | Web console items U1 to U10 | L | Stopped here: U1, U3, U4, U7, U8, U9 and U10 done; left: U2 browser smoke tests, the rest of U6 (detail views, Docker tabs, Swarm panels), and U5 and the U6 retry default, which are parked (see `code-quality.md`) |
