ARG RUST_VERSION=1.98.0

FROM oven/bun:1 AS ui-builder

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

WORKDIR /app

COPY --from=builder /app/target/release/laks /app/laks
COPY --from=ui-builder /app/ui/dist /app/ui/dist

EXPOSE 8080

ENTRYPOINT [ "/app/laks" ]

CMD ["start"]
