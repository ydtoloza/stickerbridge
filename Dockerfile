FROM rust:1-alpine AS build
# En musl, libwebp se compila desde las fuentes y queda dentro del binario (no hay ffmpeg ni libs de sistema).
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM alpine:3
COPY --from=build /src/target/release/stickerbridge /usr/local/bin/stickerbridge
USER nobody
CMD ["stickerbridge"]
