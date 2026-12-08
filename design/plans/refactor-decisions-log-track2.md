# Refactor decisions log, track 2

One line per decision taken during the refactor of `forge-agent`,
`forge-cli`, `forge-file-gateway` and `forge-catalog` without asking first:
the question, the choice, and why. Same format as
[`refactor-decisions-log.md`](refactor-decisions-log.md). Significant,
lasting choices still get a `DECISIONS.md` entry.

| Date | Step | Question | Choice | Why |
| --- | --- | --- | --- | --- |
| 2026-12-08 | C4 R1 | One error enum per agent feature, or one for the crate? | One `AgentError` for the crate (`error.rs`), with kinds (`NotFound`, `Exists`, `Denied`, `Unsupported`, `Invalid`, `Busy`, `Tool`, `Io`, `Failed`) and transparent wrappers for `io`, `serde_json`, `hyper`, `http` and join errors | R1 asks for a per-crate enum; S14 can split it by feature once the modules are folders |
| 2026-12-08 | C4 R1 | How do the messages stay byte-identical? | Every kind displays its text unchanged (`"{0}"`); `IoAt` displays `"{context}: {source}"`, which is what `format!("{path}: {e}")` gave; wrappers are `transparent` | The control plane, the helper socket and the CLI see the same bytes; a test pins each variant's text |
| 2026-12-08 | C4 R1 | How do converted and unconverted functions meet during the migration? | `impl From<AgentError> for String`, so a function still returning `Result<_, String>` can `?` a typed error; no `From<String> for AgentError` catch-all | Lets each area move alone; the reverse catch-all is the smell `FsError` has |
| 2026-12-08 | C4 R1 | Keep `CommandExecutor::execute` and `open_exec` returning `Result<_, String>`? | Keep | `forge-server`'s test `container_shell.rs` implements the trait; changing it needs a track 1 edit. The trait is the boundary where the error becomes the wire's text |
| 2026-12-08 | C4 R1 | The upload commit decided whether to keep the partial file by the error's text prefix (`upload incomplete`, `the upload was not started`, `checksum mismatch`). Keep it? | A local `CommitError { Resumable, Final }`: the three cases return `Resumable`, everything else is `Final` and removes the partial file, as before | CLAUDE.md: no conditions signalled through string prefixes; a test pins which refusals keep the file |
| 2026-12-08 | C4 R1 | Which kind does a file-system error get? | From the errno (Linux) or `io::ErrorKind` (Windows) in the one mapping function: not found, permission denied (`Denied`), read-only (`Denied`), busy, others `Failed`; the text is unchanged | The kinds are where the server will one day map not-found and denied (R1's last step needs a `forge-proto` field) |
| 2026-12-08 | C4 R1 | R1 edits files over the 500-line limit (`files/mod.rs`, `sites.rs`). Split them first? | No: R1 changes types in place and adds no code; rustfmt may lengthen a few lines. The splits are step 2 of this track | Splitting first would conflict with every R1 PR; both are planned |
| 2026-12-08 | C4 R1 | Secret redaction (`<join-token>`, `<value>`) and rewording (`docker stack deploy failed`) worked on the error text. How with a typed error? | `AgentError::map_text`, which rewrites the text and keeps the kind; kinds without their own text become `Failed` with the same bytes | The redaction stays where it was, on every error from that call, and the kind survives for the server |
| 2026-12-08 | C4 R1 | Which kind does a Docker Engine API error get? | From the HTTP status in `docker_error`: 404 `NotFound`, 409 `Exists`, other `Tool`; an unreachable socket is `Unsupported` (Docker is not installed or not running) | The status is the only reliable signal; the text is Docker's and stays unchanged |
| 2026-12-08 | C4 R1 | Catalog validators (`forge-catalog`) still return `String`. Convert them in this PR? | No: the agent maps them with `.map_err(AgentError::Invalid)`; forge-catalog's own R1 also touches `forge-server` call sites (track 1) | Keeps the agent PR inside the agent crate |
