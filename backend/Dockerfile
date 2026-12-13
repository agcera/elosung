# Build context: repository root (docker build -f backend/Dockerfile .)
FROM rust:1-trixie@sha256:df62ac7989cb1de3fe91497ed50fdb5148534baafcb75bdabef0a5f7b965f7a2 AS build
WORKDIR /src
COPY backend/ .
RUN cargo build --release --locked -p elosung-api

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 elosung
COPY --from=build /src/target/release/elosung-api /usr/local/bin/elosung-api
COPY backend/seeds/company.json /usr/local/share/elosung/company.json
ENV SEED_COMPANY_FILE=/usr/local/share/elosung/company.json
USER elosung
ENV BIND_ADDR=0.0.0.0:8080
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --retries=3 CMD curl -fsS http://127.0.0.1:8080/api/v1/health || exit 1
ENTRYPOINT ["elosung-api"]
