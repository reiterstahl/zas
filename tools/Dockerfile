# Entorno para compilar Zas hacia Windows desde Linux y probarlo con Wine.
# Las huellas fijan qué imagen se usa; Dependabot propone las nuevas.
FROM rust:1-trixie@sha256:6b610a3d7898d4531aee71ec90b7ac072f128c323e5719af8ff8a97fd1fbe663 AS compilar
RUN apt-get update && apt-get install -y --no-install-recommends \
      gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 cmake nasm \
    && rm -rf /var/lib/apt/lists/*
RUN rustup target add x86_64-pc-windows-gnu && rustup component add clippy rustfmt
ENV CARGO_HOME=/cache/cargo CARGO_TARGET_DIR=/src/target
RUN mkdir -p /cache/cargo && chmod 777 /cache /cache/cargo
RUN apt-get update && apt-get install -y --no-install-recommends nsis python3 \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src

FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979 AS probar
RUN apt-get update && apt-get install -y --no-install-recommends \
      wine wine64 xvfb xauth libgl1-mesa-dri libglx-mesa0 libegl1 imagemagick xdotool fonts-dejavu-core libxcomposite1 \
    && rm -rf /var/lib/apt/lists/*
# Wine no trae Segoe UI y DirectWrite no la reemplaza: DejaVu ocupa su nombre en las pruebas.
RUN apt-get update && apt-get install -y --no-install-recommends python3-fonttools \
    && rm -rf /var/lib/apt/lists/* && python3 -c "from fontTools.ttLib import TTFont; \
f = TTFont('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf'); \
[f['name'].setName('SegoeUI' if n.nameID == 6 else 'Segoe UI', n.nameID, n.platformID, n.platEncID, n.langID) \
 for n in list(f['name'].names) if n.nameID in (1, 4, 6, 16)]; \
f.save('/usr/share/fonts/truetype/segoe-de-prueba.ttf')"
# El instalador de NSIS es de 32 bits.
RUN dpkg --add-architecture i386 && apt-get update \
    && apt-get install -y --no-install-recommends wine32:i386 && rm -rf /var/lib/apt/lists/*

# El fuzzing necesita el Rust nocturno, por los sanitizadores.
FROM compilar AS fuzz
RUN export CARGO_HOME=/usr/local/cargo; rustup toolchain install nightly --profile minimal \
    && CARGO_TARGET_DIR=/tmp/t cargo install cargo-fuzz --locked \
    && rm -rf /tmp/t /usr/local/cargo/registry
ENV CARGO_TARGET_DIR=/src/target/fuzz
