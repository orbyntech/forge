---
title: Docs container image
description: How the documentation is packaged as a container, which tags are published and how to change the path it is served at.
sidebar:
  order: 8
---

The documentation is also published as a small container image that serves
the built site with nginx. Any host can run it behind its own reverse proxy.

| Item | Value |
| --- | --- |
| Image | `ghcr.io/orbyntech/forge-docs` |
| Tags | `sha-<short commit>` for every build of `master`, and `latest` |
| Port | `8080` (runs as a non-root user) |
| Path | `/docs/forge/` (requests to `/` redirect there) |
| Health check | `GET /healthz` |

## When an image is built

The **Docs image** workflow (`.github/workflows/docs.yml`) runs when files
under `docs/` change:

- **Pull requests** build the image to prove it still builds. Nothing is
  pushed, so pull requests from forks cannot publish.
- **Pushes to `master`** build and push `sha-<short commit>` and `latest`.
- It can also be started by hand from the Actions tab.

Release tags are not needed: every merged docs change produces a new image.

## Run it

```sh
docker run --rm -p 8080:8080 ghcr.io/orbyntech/forge-docs:latest
# http://localhost:8080/docs/forge/
```

The site is served at the same path it was built for, so a reverse proxy
forwards `/docs/forge/` to the container unchanged, without stripping the
prefix. Pin a `sha-…` tag to hold a known version, or pull `latest` on a
schedule to follow `master`.

## Change the path

The path is part of the build: every link, the search index and the sitemap
contain it. Build with another path to serve it elsewhere:

```sh
docker build --build-arg DOCS_BASE=/help/forge \
  --build-arg DOCS_SITE=https://example.com -t forge-docs docs/
```

The same variables work without Docker:

```sh
cd docs
DOCS_BASE=/docs/forge DOCS_SITE=https://orbyntech.com npm run build
```

Content links stay written as `/docs/...` (see the docs guidelines).
`docs/src/plugins/base-links.mjs` rewrites them to the chosen path. The
link check runs only on the default `/docs` build, which CI already does.
