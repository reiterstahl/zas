# Entorno para compilar Zas hacia Windows desde Linux y probarlo con Wine.
FROM rust:1-trixie AS compilar
RUN apt-get update && apt-get install -y --no-install-recommends \
      gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 cmake nasm \
    && rm -rf /var/lib/apt/lists/*
RUN rustup target add x86_64-pc-windows-gnu && rustup component add clippy rustfmt
ENV CARGO_HOME=/cache/cargo CARGO_TARGET_DIR=/src/target
RUN mkdir -p /cache/cargo && chmod 777 /cache /cache/cargo
WORKDIR /src

FROM debian:trixie-slim AS probar
RUN apt-get update && apt-get install -y --no-install-recommends \
      wine wine64 xvfb xauth libgl1-mesa-dri libglx-mesa0 libegl1 imagemagick xdotool \
    && rm -rf /var/lib/apt/lists/*
