# Refactor decisions log

One line per decision taken during the refactor without asking first:
the question, the choice, and why. The maintainer reads this daily and
says when a choice should change. Significant, lasting choices still get
a `DECISIONS.md` entry.

| Date | Step | Question | Choice | Why |
| --- | --- | --- | --- | --- |
| 2026-12-07 | S5 step 3 | How should a moved check report "throttled" without a `DomainError` variant for it? | Each moved check returns a small outcome enum (`DeviceCodeLookup`, `StepUpCode`, `TestSendError`); the handler maps it to the same response as before | Adding a `DomainError` variant would change error mapping for every caller; the enum keeps the responses byte-identical |
| 2026-12-07 | S5 step 3 | Where does the step-up check of `/auth/step-up` go, which shares its throttle key with node revoke and remove? | Both move into one `LoginThrottle::step_up_code`, in the same commit | It is one check with one key; two copies would let them drift apart |
| 2026-12-07 | S5 step 3 | The test send's limiter (`rate_limit::Windows`) is shared with code outside S5. How does `SystemEmail` reach it? | `SystemEmail::send_test` takes the limiter as a closure; the key, limit and window move into the service | `forge-identity` must not name a `forge-server` type at step 4; the limiter's own move belongs with C5's `Clock` work |
| 2026-12-07 | S5 step 3 | Three PRs, one per check (the earlier rule), or one? | One PR, one commit per check | The new working mode allows one PR per extraction step when each commit is a move |
| 2026-12-07 | Fix | New wasmtime advisories have no 49.x fix. Downgrade to 48.0.11 or upgrade? | Upgrade to 51.0.1 (#225) | The newest patched stable release; the plugin runner built unchanged and its sandbox tests pass |
| 2026-12-07 | S5 step 4 | How do forge-server's paths reach the moved modules during the move? | `pub use forge_identity::<module>` in `lib.rs` for step 4; step 6 points every path at `forge_identity` and removes them | Keeps the move commit free of path edits in 20 files |
| 2026-12-07 | S5 step 5 | `record_admin_address` took `&Platform`, which holds the store. How does the sign-in state call it without a store? | It takes `AdminAddressSources`: the settings port, the address handles, the clock and the configured names, built in `state.rs` | The area keeps no store; the address handles are shared, so runtime changes still apply |
| 2026-12-07 | S5 step 5 | Which job handlers does the sign-in crate export? | None: S5 has no job handlers. The access sweeper loop stays started from `lib.rs` | Nothing to register; moving the loop's start-up is S12's `state.rs` work |
