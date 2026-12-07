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
