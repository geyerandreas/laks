ARG RUST_VERSION=1.100.1

FROM oven/bun:1.5.0 AS ui-builder

WORKDIR /app/ui

COPY ui/package.json ui/bun.lock ./
RUN bun install --frozen-lockfile

COPY ui/ ./
RUN bun run build

FROM rust:${RUST_VERSION}-bookworm AS builder

WORKDIR /app

COPY Cargo.toml Cargo.lock ./

COPY crates/ crates/

RUN cargo build --locked --release --package laks

FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /app/target/release/laks /app/laks
COPY --from=ui-builder /app/ui/dist /app/ui/dist

RUN mkdir -p /app/.laks && chown -R 10001:10001 /app/.laks

USER 10001:10001

EXPOSE 8080

ENTRYPOINT ["/app/laks"]
CMD ["start"]
