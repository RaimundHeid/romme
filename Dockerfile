FROM rust:1-slim-bookworm AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY web ./web
RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime

COPY --from=builder /app/target/release/romme /usr/local/bin/romme

ENV PORT=3000 \
    BIND_ADDR=0.0.0.0:3000

EXPOSE 3000
USER 65534:65534
STOPSIGNAL SIGTERM

ENTRYPOINT ["/usr/local/bin/romme"]
