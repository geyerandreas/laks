# syntax=docker/dockerfile:1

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

RUN strip /app/target/release/laks && mkdir -p /app/.laks

FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f AS runtime

WORKDIR /app

COPY --link --from=builder /app/target/release/laks /app/laks
COPY --link --from=builder --chown=10001:10001 /app/.laks /app/.laks
COPY --link --from=ui-builder /app/ui/dist /app/ui/dist

USER 10001:10001

LABEL org.opencontainers.image.source="https://github.com/geyerandreas/laks" \
    org.opencontainers.image.licenses="MIT"

EXPOSE 8080

ENTRYPOINT ["/app/laks"]
CMD ["start"]
