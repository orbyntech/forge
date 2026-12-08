# Refactor decisions log: track 3 (web console)

One line per decision taken on the console items U1 to U10 without asking
first: the question, the choice, and why. Same format as
`refactor-decisions-log.md`. Significant, lasting choices also get a
`DECISIONS.md` entry (D-280 to D-299).

| Date | Step | Question | Choice | Why |
| --- | --- | --- | --- | --- |
| 2026-12-08 | U1 | Which linter, when typescript-eslint needs TypeScript ≤ 6.0 and the console builds with TypeScript 7? | ESLint 10 + typescript-eslint 8 + `eslint-plugin-react-hooks` 7 + `globals` (all MIT) in a separate package, `src/console/lint/`, with its own TypeScript 6.0 (D-280) | Keeps the build on TypeScript 7; oxlint and knip need AVX2 and crash on some developer machines |
| 2026-12-08 | U1 | Which rules? | `@eslint/js` and typescript-eslint recommended, plus `rules-of-hooks` and `exhaustive-deps`, all errors, `--max-warnings 0`, unused disable directives are errors | The plan asks for the hooks checks; the recommended sets found only a few real findings |
| 2026-12-08 | U1 | The hooks plugin's React Compiler rules (`set-state-in-effect` 41, `refs` 19, `purity` 18, `preserve-manual-memoization` 10, `immutability` 1)? | Off for now | They flag the reset-on-open and derived-state effects that U4 and U7 remove; turning them on is a later step |
| 2026-12-08 | U1 | How to fix `x ?? []` feeding a `useMemo` or `useEffect` dependency (17 sites)? | `useMemo(() => q.data ?? [], [q.data])` | Standard React; a stable empty array changes no output, only skips needless recomputation |
| 2026-12-08 | U1 | `(e.preventDefault(), move(1))` comma statements flagged by `no-unused-expressions` | Rewritten as `{ e.preventDefault(); move(1); }`; ternary and `&&` statements allowed by option | Same behaviour; the comma form was the only pattern the rule found |
| 2026-12-08 | U1 | Unused-exports check: knip (needs AVX2) or a script? | A 100-line script on the TypeScript parser, with a baseline of the 392 existing unused exports that may only shrink | Runs everywhere; deleting 392 exports in one PR would be a large unrelated change |
| 2026-12-08 | U1 | `npm run lint` needs a CI step, and the root `CLAUDE.md` and `CONTRIBUTING.md` command lists; track 3 changes only `src/console` and `docs/` | Parked in `refactor-parked.md`; the docs contributing page lists the command | The workflow and root files belong to the maintainer |
| 2026-12-08 | U2 | Test runner and environment? | Vitest 5 (MIT) in Node, no jsdom (D-281) | Shares Vite's transform; the listed targets are pure functions |
| 2026-12-08 | U2 | `toWire`/`fromWire`/`relName` (`Dns.tsx`) and the subnet maths (`FabricForm.tsx`) are private to page components | Tested when U4 moves them into modules | Exporting from a page only for a test would be undone by the move |
| 2026-12-08 | U2 | Browser smoke tests (login with step-up, file edit conflict, stack deploy, add node) | Not in this PR; left open under U2 | They need a browser runner (Playwright) and a running server; a larger, separate choice |
| 2026-12-08 | U10 | Where does the badge tone type live? | `export type Tone` in `ui.tsx`; `Badge`, `Tag`, `SEV_TONE`, `DELIVERY_TONE` and the alarm `STATE_TONE` use it | `keyof typeof toneClass` was `string`, which forced the `as never` casts |
| 2026-12-08 | U10 | The terminal's search colours are hex because xterm takes colours, not CSS | Moved to `terminal/themes.ts` beside the terminal schemes, the documented exception | Keeps raw colours in one file |
| 2026-12-08 | U10 | How does `Layout` use `SIDEBAR_WIDTH` in a responsive class? | A `--sidebar-w` custom property set inline and `md:ml-(--sidebar-w)` | Tailwind needs static class names; the width now has one definition |
| 2026-12-08 | U10 | `--text-2xs`/`--text-sm-dense` tokens for the 856 `text-[11px]`/`text-[13px]` uses, and splitting `ui.tsx` into `ui/` | Later, as their own PRs | Large mechanical diffs; kept apart from the small fixes |
| 2026-12-08 | U9 | Where do the shared formatters and `errorText` live? | `src/lib/format.ts` and `src/lib/errors.ts`; `ui.tsx`, `Traffic.tsx` and `app/toast.tsx` re-export them | One definition each without touching the ~200 existing imports |
| 2026-12-08 | U9 | Charts showed sizes as `KB` (`fmtBytes`) and the rest as `KiB` (`bytes`) | Charts use `bytes` and `bytesRate`; `fmtBytes` and `fmtRate` are gone | The console's rule: binary units for sizes, `bytesRate` for throughput |
| 2026-12-08 | U9 | The process panel's `12.4K` sizes and `3 days, 04:12:33` uptime | Kept, renamed `htopBytes` and `htopUptime` | The panel mimics htop on purpose; the rename ends the shadowing of the shared `bytes` |
| 2026-12-08 | U9 | Four inline `e instanceof Error` variants differ (status-specific text, first line only, `?? ""`) | Left as they are | They are not copies of `errorText` |
| 2026-12-08 | U9 | A generic `usePref<T>(key, fallback)` with JSON, as the plan sketches? | `readPref`/`writePref` (raw text), `readJsonPref`/`writeJsonPref` and `usePref(key, decode, encode)` in `app/prefs.tsx` | Existing keys store raw strings (`cards`, `1`, `hidden`) and JSON; a JSON-only helper would drop users' saved choices once |
| 2026-12-08 | U7 | Move FileViewer to `useQuery`? | No; each load takes a ticket and a superseded one drops its result | The content seeds an editable buffer that a background refetch must not replace; the parent already remounts per path |
| 2026-12-08 | U7 | HealthTab's two effects with suppressed dependencies | Render-time adjustments keyed on `q.data` and the validation `errors` | Same triggers, reads current state, no reducer needed |
| 2026-12-08 | U8 | `TypedConfirm` wording is DNS-specific | Props with neutral defaults; the DNS page passes its own text | Reusable without changing what DNS users see |
| 2026-12-08 | U3 | How do moved mutations keep their toasts and form resets, which run in hook-level `onSuccess`/`onError`? | Domain hooks take optional `MutationCallbacks` (`src/api/mutation.ts`) and call them where the old callbacks ran, before or after the invalidation as before | Mutate-level callbacks skip when the component unmounts; hook-level ones keep the exact old behaviour |
| 2026-12-08 | U3 | Where do the settings, service-account, process, SFTP grant and trash queries go? | `api/settings.ts`, `api/processes.ts`, `api/agentUpdates.ts`, `api/files.ts` and the existing `useServerLogins` in `api/hooks.ts` | One module per area; keys and URLs unchanged |
| 2026-12-08 | U4 | `RenameNodeDialog`'s reset effect also re-seeds the fields when the node or its DNS name changes while open; mounting only while open would lose that | A render-time adjustment on the same four values (open, node, label set, label) | Same triggers without an effect, as for HealthTab (U7) |
