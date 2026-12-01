# Orbyn Forge documentation as a static-site container.
# Build:  docker build -t forge-docs docs/
# Run:    docker run --rm -p 8080:8080 forge-docs   ->  http://localhost:8080/docs/forge/
#
# The base path is fixed at build time (every link, the search index and the
# sitemap contain it). Change it with --build-arg DOCS_BASE=/some/path.

FROM node:24-alpine AS build
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY . .
ARG DOCS_BASE=/docs/forge
ARG DOCS_SITE=https://orbyntech.com
ENV DOCS_BASE=${DOCS_BASE} DOCS_SITE=${DOCS_SITE} ASTRO_TELEMETRY_DISABLED=1
RUN npm run build && mkdir -p /out && cp -r dist "/out/root"

FROM nginxinc/nginx-unprivileged:1.29-alpine
ARG DOCS_BASE=/docs/forge
COPY nginx.conf /etc/nginx/templates/default.conf.template
# Served at the same path it was built for, so a reverse proxy can pass
# requests through without rewriting them.
COPY --from=build /out/root /usr/share/nginx/html${DOCS_BASE}
ENV DOCS_BASE=${DOCS_BASE}
EXPOSE 8080
