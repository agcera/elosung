# Render: web app and API in one image (one free web service). Build context: repository root.
FROM rust:1-trixie@sha256:df62ac7989cb1de3fe91497ed50fdb5148534baafcb75bdabef0a5f7b965f7a2 AS api
WORKDIR /src
COPY backend/ .
# Render's builder has 8 GB; the default is one compiler per CPU core.
ENV CARGO_BUILD_JOBS=2
RUN cargo build --release --locked -p elosung-api

FROM node:24-slim@sha256:115c0283a4266dd3efe6c0cd3841738842d8fd66fb8b4fd2eebbaee2ff7d27b8 AS web
WORKDIR /app
RUN npm install -g corepack@latest && corepack enable
COPY app/package.json app/pnpm-lock.yaml app/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY app/ .
# Unused here: makes the export wait for the Rust build, so their memory peaks do not add up.
COPY --from=api /src/target/release/elosung-api /tmp/api-built
ARG EXPO_PUBLIC_API_URL
RUN test -n "$EXPO_PUBLIC_API_URL" && pnpm exec expo export --platform web --output-dir dist --max-workers 2

FROM caddy:2.11.9-alpine@sha256:003a97808e781aa9f7e75cc2f43d34d461099031faf5e20faefb9f61126836f0 AS caddy

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home-dir /nonexistent elosung
COPY --from=caddy /usr/bin/caddy /usr/local/bin/caddy
COPY --from=api /src/target/release/elosung-api /usr/local/bin/elosung-api
COPY --from=web /app/dist /srv
COPY backend/seeds/company.json /usr/local/share/elosung/company.json
COPY deploy/render/Caddyfile /etc/caddy/Caddyfile
COPY deploy/render/start.sh /usr/local/bin/start.sh
ENV SEED_COMPANY_FILE=/usr/local/share/elosung/company.json \
    XDG_CONFIG_HOME=/tmp/caddy-config \
    XDG_DATA_HOME=/tmp/caddy-data \
    PORT=10000
USER elosung
EXPOSE 10000
HEALTHCHECK --interval=30s --timeout=5s --retries=3 CMD curl -fsS http://127.0.0.1:${PORT}/api/v1/health || exit 1
ENTRYPOINT ["/usr/local/bin/start.sh"]
