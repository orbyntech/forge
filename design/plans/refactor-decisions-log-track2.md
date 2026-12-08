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
