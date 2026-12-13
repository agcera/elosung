# Build context: repository root (docker build -f backend/Dockerfile .)
FROM rust:1-trixie AS build
WORKDIR /src
COPY backend/ .
RUN cargo build --release --locked -p elosung-api

FROM debian:trixie-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 elosung
COPY --from=build /src/target/release/elosung-api /usr/local/bin/elosung-api
USER elosung
ENV BIND_ADDR=0.0.0.0:8080
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --retries=3 CMD curl -fsS http://127.0.0.1:8080/api/v1/health || exit 1
ENTRYPOINT ["elosung-api"]
