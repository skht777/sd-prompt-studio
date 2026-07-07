# 1. フロントエンドビルド
FROM node:24-alpine AS frontend
WORKDIR /build
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

# 2. バックエンドビルド (依存クレートを stub でキャッシュ)
FROM rust:1-bookworm AS builder
RUN apt-get update -qq && apt-get install -y -qq mold && rm -rf /var/lib/apt/lists/*
WORKDIR /build
COPY backend/Cargo.toml backend/Cargo.lock ./
# コンテナ内は汎用 CPU 向けにビルド (target-cpu=native を使わない)
ENV RUSTFLAGS="-C link-arg=-fuse-ld=mold"
RUN mkdir src && echo "fn main() {}" > src/main.rs && echo "" > src/lib.rs \
    && cargo build --release && rm -rf src
COPY backend/src ./src
RUN touch src/main.rs src/lib.rs && cargo build --release

# 3. ランタイム
FROM debian:bookworm-slim
RUN apt-get update -qq && apt-get install -y -qq curl ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd -r -s /usr/sbin/nologin studio
WORKDIR /app
COPY --from=builder /build/target/release/sd-prompt-studio-backend ./
COPY --from=frontend /build/dist ./static
# seeds (モデルプリセット・静的シード) — 起動時に必須ロードされる
COPY seeds ./seeds
ENV SEEDS_DIR=/app/seeds
# WORKDIR /app からは既定値 ../data が /data に解決されてしまうため、両 DB とも明示する
ENV CATALOG_PATH=/app/data/catalog.sqlite
ENV USER_DB_PATH=/app/data/user.sqlite
RUN mkdir -p /app/data && chown studio /app/data
USER studio
EXPOSE 8000
HEALTHCHECK --interval=30s --timeout=3s CMD curl -fsS http://localhost:8000/api/health || exit 1
CMD ["./sd-prompt-studio-backend", "--host", "0.0.0.0", "--port", "8000"]
