# syntax=docker/dockerfile:1.6

# ---------- Builder ----------
FROM rust:1.90-alpine AS builder

RUN apk add --no-cache musl-dev

WORKDIR /build

# Cache deps layer: copy manifests first.
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src && echo 'fn main(){}' > src/main.rs \
 && cargo build --release \
 && rm -rf src

# Real source.
COPY src ./src
COPY tests ./tests

# Touch so cargo rebuilds with the real code.
RUN touch src/main.rs && cargo build --release

# ---------- Runtime ----------
FROM alpine:3.20

RUN adduser -D -u 1000 yl
WORKDIR /work
USER yl

COPY --from=builder /build/target/release/yaml-lint /usr/local/bin/yaml-lint

ENTRYPOINT ["/usr/local/bin/yaml-lint"]
CMD ["--help"]
