# Refactor: parked items

Work the refactor did not do because it would weaken a security check, change
the REST API, the wire format or the database schema, risk data loss, or
could not meet its step's "Done when". Each entry says what was parked and
what is needed from the maintainer. Tracks append their own sections:
track 1 (server), track 2 (agent, CLI, catalog), track 3 (console).


## Track 3: run the console's lint (and later its tests) in CI and the root command lists

U1 added `npm run lint` in `src/console` (D-280). Track 3 changes only
`src/console` and `docs/`, so these one-line edits are the maintainer's:

- `.github/workflows/ci.yml`, job `web`, step **UI**: run
  `npm ci && npm run lint && npm run build` (U1's "Done when" asks for lint in
  CI). When U2 lands, add `npm test` the same way.
- The command lists in the root `CLAUDE.md` (**Commands**), `CONTRIBUTING.md`
  (step 5) and `src/console/CLAUDE.md`: add `npm run lint` (and `npm test`
  after U2) beside `npm run build`. The docs contributing page already lists
  them.
