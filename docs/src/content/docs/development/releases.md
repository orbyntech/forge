---
title: CI and releases
description: What CI checks on every push, and how a tag becomes a signed, self-contained release.
sidebar:
  order: 6
---

GitHub Actions does two things: it verifies every push and pull request
with light builds, and it builds releases on their release branch and signs
and publishes them from tags.
Everything heavier, such as the installer test and the fleet benchmark, is
a local tool you run by hand.

## Continuous integration

`.github/workflows/ci.yml` runs on every push to `master` or `develop` and on
pull requests into either. It runs light jobs only. Jobs whose files did not
change are skipped, except on **full** runs: pushes to `master` or `develop`,
pull requests into either, `[full-ci]` in the commit message, and manual runs with **full**
ticked (unticked by default).

| Job | Checks | Runs |
| --- | --- | --- |
| Plan | which jobs the changed files need | always |
| Lint (Linux) | `cargo fmt --check`, the debt counts, `cargo clippy -D warnings` | always |
| Test (Linux) | `cargo nextest run --workspace`, then the documentation tests | always |
| Rust (Linux) | that **Lint** and **Test** passed; the check `master` requires | always |
| Rust (Windows) | clippy, build, tests | full runs or agent changes |
| cargo deny + cargo audit | licences, advisories, sources | changes to `Cargo.lock`, a `Cargo.toml`, `deny.toml` or `.cargo/audit.toml`, full runs included; manual runs with **full** |
| Store on PostgreSQL | builds with the `postgres` feature | store or lockfile changes |
| UI and docs | `npm ci && npm run build` for each, then `npm audit --omit=dev --audit-level=high` | web changes |

The jobs run at the same time. A new commit cancels the older run of the same
pull request.

`.github/workflows/supply-chain.yml` runs `cargo deny check` and
`cargo audit` against `master` once a day, and by hand from **Actions** →
**Supply chain** → **Run workflow**. A new advisory or a yanked crate fails
this run, not unrelated pull requests. A failing run opens an issue titled
**Supply chain check failing on master**, or comments on it when it is
already open. Fix the dependency in its own pull request: changing
`Cargo.lock` runs the checks there too.

### Runners

Every job runs on a GitHub-hosted runner: `ubuntu-latest` for Linux jobs,
`ubuntu-24.04-arm` for the arm64 release build and `windows-latest` for the
Windows tests and build. Nothing is built for
macOS. The repository is public, so these minutes are free.

- **Build wrapper.** `scripts/ci/build.sh light|heavy <command>` wraps the
  console and Windows builds of a release and runs them under `nice` and
  `ionice`. On GitHub-hosted runners it takes no lock.
- **Release builds** use `-j 4` (`FORGE_CI_BUILD_JOBS`). Each Alpine build
  container is capped with
  `FORGE_CI_CONTAINER_OPTS="--memory=14g --memory-swap=14g"`, so a link that
  runs away fails the job with a clear error.
- **Latest wins.** `ci.yml` runs cancel the older run
  of the same ref. A newer release dry run of the same tag, or a newer push
  to the release branch, replaces the older one. A tagged release is never
  cancelled.
- **Build cache.** Rust jobs use `Swatinem/rust-cache`. Pull requests read the
  cache; only pushes to `develop` and `master` save it, which keeps the
  repository under GitHub's 10 GB limit.

### Repository settings

Maintainers keep these settings on `orbyntech/forge`:

| Setting | Value |
| --- | --- |
| Branch protection on `master` | Require a pull request and green CI; no direct or force pushes; only organization admins merge, create tags or publish releases |
| **Actions** → fork pull request workflows | Require approval for first-time contributors |
| **Security** → private vulnerability reporting | Enabled (see `SECURITY.md`) |
| Actions secret `FORGE_RELEASE_KEY` | The release signing key (see [The release signing key](#the-release-signing-key)); the only secret the workflows use |

## Releasing

Each step needs a maintainer's go-ahead.

1. Create the branch `chore/release-X.Y.Z` from `develop`
   (`chore/release-X.Y.Z-rc-NN` for a release candidate). The name matters:
   every push to it [builds that version](#building-before-the-tag).
2. Set the version in the workspace `src/forge/Cargo.toml` (`[workspace.package]
   version`). For release candidates the tag adds `-rc-NN` to it.
3. Write the [highlights](#highlights) to
   `scripts/packaging/release-notes/<tag>.md`. A stable release is not
   published without them; for a release candidate they are optional.
4. Push the branch, open its pull request into `master`, and merge it when
   CI passes. Wait for the full CI run on `master` to pass.
5. Run the release [dry run](#dry-run) on `master`, download its
   `release-assets` and run the installer test against those packages on
   Debian and a RHEL-like, on your own machine:

   ```sh
   gh run download <run-id> -n release-assets -D /tmp/rc
   FORGE_TEST_ASSETS=/tmp/rc/assets bash scripts/packaging/test-install.sh debian:bookworm
   FORGE_TEST_ASSETS=/tmp/rc/assets bash scripts/packaging/test-install.sh rockylinux:9
   ```

6. Tag the `master` commit and push the tag:

   ```sh
   git tag -a v0.2.0-rc-01 origin/master -m "Orbyn Forge 0.2.0-rc-01"
   git push origin v0.2.0-rc-01
   ```

| Tag | Release |
| --- | --- |
| `vX.Y.Z` | Stable. The commit must be on `master`. Marked "latest" |
| `vX.Y.Z-rc-NN` | GitHub pre-release. Never "latest", so `/releases/latest`, the self-updater's feed and `get-forge.sh` without `--version` keep the last stable release. Installs that run a pre-release are offered newer ones |

A tag that does not match `src/forge/Cargo.toml` fails in the first job. To fix a
tag, delete it (`git push origin :refs/tags/<tag>`), fix, and tag again.

### Building before the tag

A push to `chore/release-X.Y.Z` runs `.github/workflows/release.yml` without
signing or publishing: it builds every binary and checks the packages while
the pull request is reviewed. The run fails at once when a stable version has
no highlights or the branch name does not match `src/forge/Cargo.toml`.

A tag, or a dry run, then looks for that build in the job **Find a finished
build** (`scripts/ci/find-build.sh`). It uses the binaries only when all of
these are true:

- a push to the release branch of this repository started the run. Pull
  requests and forks cannot start such a run;
- the commit has the same Git tree as the commit to release, so every file is
  the same, build scripts and workflow included;
- the run succeeded, and its seven `bin-*` artifacts still exist. GitHub keeps
  them for 14 days.

A run for the same source that is not finished yet is waited for, up to 45
minutes. In every other case the release builds as usual; the job's notice
says why. The usual reason is that `master` got another change after the
branch was built. Merge `master` into the release branch before you merge the
pull request to avoid that.

The server reports the commit of the release branch as its build, not the
merge commit that carries the tag. Their files are identical.

### Highlights

The highlights tell operators what a release is for. They head the release
notes on GitHub, and the console shows them on **Settings** → **Updates**
before an operator installs the update. Commit the file before you tag: the
workflow reads it from the tagged commit.

Write for people who run Forge, not for people who change it:

1. Start with one or two sentences on what the release is for.
2. Add short lists under the headings that apply, and leave out the others:

| Heading | List |
| --- | --- |
| `## New` | What operators can do now that they could not do before |
| `## Improved` | What works better than before |
| `## Fixed` | Problems that are gone, described as the operator saw them |
| `## Before you update` | What to check or change first, such as a changed default or a flag that scripts must pass |

Do not use the headings `## Install`, `## Files` or `## Verify`.
`release-notes.sh` adds those sections itself, and the console ends the
summary at the first one, so the script rejects a file that contains them.

:::caution
The repository is public, and so is this file from the first push. Do not
describe a security gap that is not fixed yet.
:::

### What the release workflow does

`.github/workflows/release.yml` runs on the tag push, and on pushes to a
release branch without the signing in step 5 and without step 6:

1. **Check tag, version and signing key** (seconds): the tag format, that a
   stable tag is on `master` (a warning for a release candidate), that the
   tag matches `src/forge/Cargo.toml`, and that the `FORGE_RELEASE_KEY` secret holds
   the private half of `RELEASE_PUBLIC_KEY` (ring's PKCS#8 document ends
   with the public key) and that the scripts and docs pin that key. It also
   checks the [highlights](#highlights): a stable release that would be
   published without them fails; a release candidate or a dry run gets a
   warning. A reserved heading in them always fails.
2. **Find a finished build**: looks for the binaries that the
   [release branch](#building-before-the-tag) built from the same source. When
   it finds them, steps 3 and 4 are skipped.
3. **Web console**: builds `src/console` once and shares it as an artifact.
4. **Build** each target: `forge-server`; the agent, `forge-plugin-runner`,
   `forge-analytics-worker` and `forge-dns`; and the `forge` CLI with its own
   `cargo build -p forge-cli` (its features stay out of the server and agent
   binaries). Linux targets (`x86_64-unknown-linux-musl`,
   `aarch64-unknown-linux-musl`) build natively in a pinned Alpine container
   (`scripts/ci/alpine.sh`), aarch64 on an ARM runner, after restoring the
   [prebuilt DuckDB](#prebuilt-duckdb); Windows
   (`x86_64-pc-windows-msvc`) with `cargo` and `link.exe`. The release version
   is compiled in (`FORGE_BUILD_VERSION`). The job checks architecture and
   static linking, and that the server reports the version.
5. **Package and sign**: checks that the server reports the version.
   `scripts/packaging/package.sh` assembles the
   tarballs, the Windows zip, the raw binaries the updater downloads and the
   CLI binaries, each package with `dist/MANIFEST.json` naming the version;
   it adds `get-forge.sh` and `get-forge.ps1`. `check-release.sh` checks
   that every expected asset exists, each package's layout, the manifest
   version, and that packaged binaries equal the raw ones. Then it writes
   `SHA256SUMS`, signs it with the built server, checks the key again, and
   verifies the signature independently with OpenSSL the way users do
   (`get-forge.sh --verify-only`). `release-notes.sh` writes the notes. All
   of it is kept as the `release-assets` artifact for 14 days.
6. **Publish**: creates the release in this repository as a draft, uploads
   the assets, then publishes it (pre-release for `-rc-NN`). Only this job
   has write access, through the workflow's `GITHUB_TOKEN`.

The asset names are a public contract: `install.sh`, `install.ps1`,
`get-forge.*`, the server's self-updater (`update.rs`) and `forge update`
depend on them. Change them only together with those and the docs, and
record the change in `DECISIONS.md`.

### Prebuilt DuckDB

Compiling DuckDB's bundled C++ (`libduckdb-sys`) takes about 20 of a Linux
release build's 33 minutes, and a tag build cannot use caches from other
tags. `.github/workflows/duckdb-prebuilt.yml` therefore compiles the release
dependencies once per target and publishes them to GHCR:

```text
ghcr.io/orbyntech/forge-duckdb:<libduckdb-sys version>-<rustc version>-<target>-<hash>
ghcr.io/orbyntech/forge-duckdb:<libduckdb-sys version>-<rustc version>-<target>
```

The hash covers what decides how the dependencies are built: the external
packages in `Cargo.lock`, every `Cargo.toml` without the workspace version,
Cargo's configuration, the image and the package selection. A version bump
does not change it. The name without a hash is the newest artifact.

The workflow uses the same pinned image, in-container paths (`/work`,
`/cargo`, `/work/src/forge/target/alpine`) and package selection as the
release, so Cargo considers the restored dependencies up to date. The release
then compiles only the workspace crates (`forge-*`). The workflow itself does
not compile those: `scripts/ci/deps-only-rustc.sh` stands in for the compiler
and leaves empty files for them.

Each Linux target builds in three parallel jobs that all restore the
artifact, because linking keeps about one core busy per binary:

| Job | `alpine.sh build <target> …` | Binaries |
| --- | --- | --- |
| **Build <target> (server)** | `server` | `forge-server` |
| **Build <target> (services)** | `services` | the agent and its helper, the plugin runner, the analytics worker, `forge-dns` |
| **Build <target> (cli)** | `cli` | `forge` |

The first two select the same packages and differ only in what they link, so
features unify as in one build. The package job merges their
`bin-<target>-<group>` artifacts. Each job also keeps a
`timings-<target>-<group>` artifact, Cargo's report of how long every crate
and link took.

The release's **Restore the prebuilt DuckDB** step logs one of:

- `prebuilt DuckDB restored from …-<hash>`: only the workspace crates compile;
- `no prebuilt dependencies for this exact Cargo.lock and features`: it uses
  the newest artifact, and Cargo compiles the dependencies that changed.
  Expect a longer build if DuckDB is one of them;
- `prebuilt DuckDB not found` or `mismatched`: the release compiles all
  dependencies. It never fails the build.

**Refreshing.** The workflow runs on pushes to `develop` and `master` that
change `Cargo.lock`, a `Cargo.toml`, Cargo's configuration, the build scripts
or the workflow. It ends within a minute or two when the artifact for the hash exists.
Otherwise it starts from the newest artifact and compiles what changed. DuckDB
compiles again only for another DuckDB version or feature, or another Rust
version. After such a change, wait for the run on `develop` before you tag.

To compile everything again, run it by hand with **clean** ticked (**Actions**
→ **Prebuilt DuckDB** → **Run workflow**). The image is pinned by digest in
`scripts/ci/alpine.sh`; update the tag and digest together.

The publishing job has `packages: write` through `GITHUB_TOKEN`; the release
build reads with `packages: read`. Nothing else needs a secret.

### Dry run

A manual run with **publish** unticked runs every job except **Publish**
and builds the branch you run it on, named as the tag you give, which need
not exist yet. It uses the binaries of the release branch when the source is
the same; tick **rebuild** to compile them again. Use it before tagging:

```sh
gh workflow run release.yml --ref master -f tag=v0.2.0-rc-01 -f publish=false
gh run watch "$(gh run list --workflow release.yml --limit 1 --json databaseId --jq '.[0].databaseId')"
```

Download the `release-assets` artifact to check the packages and notes.
With **publish** ticked, a manual run builds the existing tag and publishes
it again; existing assets are replaced (`--clobber`).

### Where releases are published

Source and releases live in the same public repository, `orbyntech/forge`,
under the Apache License 2.0 (the root `LICENSE`, shipped in every package
as `LICENSE.txt`). Releases appear under **Releases** on GitHub.

Running installs see a new stable release within six hours (or at once with
**Check again**) and offer the update.

### The release signing key

The key is Ed25519. The public half is compiled into Forge
(`RELEASE_PUBLIC_KEY` in `src/forge/crates/protocol/forge-sdk/src/release.rs`) and pinned
in `get-forge.sh`, `get-forge.ps1` and the installation guide;
the private half is the repository secret **`FORGE_RELEASE_KEY`** (base64
PKCS#8):

```sh
forge-server release keygen            # prints a new private and public key
FORGE_RELEASE_KEY=… forge-server release pubkey
FORGE_RELEASE_KEY=… forge-server release sign SHA256SUMS > SHA256SUMS.sig
```

Rotating the key means shipping a release (signed with the old key) whose
binary carries the new public key; releases after that are signed with the
new key.

### Testing packages locally

`scripts/packaging/test-install.sh` is a local tool; CI does not run it. It
needs Docker and runs privileged systemd containers.

```sh
bash scripts/packaging/test-install.sh --syntax-only     # no Docker
FORGE_TEST_ASSETS=/tmp/rc/assets bash scripts/packaging/test-install.sh rockylinux:9   # the dry run's packages
FORGE_TEST_BIN=target/cross/x86_64-unknown-linux-musl/release bash scripts/packaging/test-install.sh   # your own build, Debian 12
```

With `FORGE_TEST_ASSETS` the test uses the dry run's packages and their
real signature, checked against the pinned release key; the upgrade step
then re-installs the same version. Without it, the test packages two versions from x86_64 musl binaries, signs them with a
throwaway key and serves them as a `file://` mirror of GitHub Releases
(`FORGE_RELEASES_URL`, `FORGE_RELEASE_PUBLIC_KEY`). In a clean systemd
container it checks that a tampered package is refused before anything is
installed, installs with `get-forge.sh --version`, re-installs from a local
package with `--file`, upgrades to "latest", and uninstalls with and
without `--purge`. After the install it checks the console, the API, the
node installer and agent downloads, the analytics worker on `3832` with
DuckDB, the agent folder's `MANIFEST.json` and file permissions. Set
`DB=1` to install with `--db-local` as well, the path that differs most
between Debian and RHEL-likes. `DOCKER="sudo docker"` runs Docker through
sudo.

## Testing releases locally

`scripts/setup_testing/` stands in for GitHub Releases on your own machine,
so lab VMs can install from a "release" and self-update without anything
being copied to them:

```sh
python3 scripts/setup_testing/publish.py         # build, package, sign, publish
python3 scripts/setup_testing/feed_server.py     # serve on 192.0.2.1:8000
```

`publish.py` versions each build `<next patch version>-dev.<yyyyMMdd.HHmmss>`
(for Cargo version `0.1.0`: `0.1.1-dev.…`, compiled in with
`FORGE_BUILD_VERSION`) and signs it with a local dev key. Forge orders a dev
build or release candidate of `X.Y.Z` below `X.Y.Z`, so the dev build of the
next version sorts above the last release and below the next one.
The local release holds the Linux x86_64 assets, with the CLI as
`forge-cli-x86_64-unknown-linux-musl`; the script prints its size. Add `--arm`
to also build the Linux arm64 (`aarch64`) assets. It cross-compiles with
`cross`, which needs Docker (`cargo install cross --locked`). The CLI
reports its Cargo version, not the dev version.
On the lab server, point the updater at the feed and trust that key:

```toml
[update]
feed_url = "http://192.0.2.1:8000/repos/orbyntech/forge/releases/latest"
public_key = "<scripts/setup_testing/.keys/release.pub>"
```

The console then offers each new local build under **Update to …**. See
`scripts/setup_testing/README.md` for the first install and firewall setup.
The dev key and published files are git-ignored; never use the dev key for
real releases.
