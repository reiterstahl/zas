# Un escritorio Linux sin pantalla, con otros visores, para comparar y probar Zas.
FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979 AS probar
RUN apt-get update && apt-get install -y --no-install-recommends \
      xvfb openbox xdotool imagemagick x11-utils dbus dbus-x11 fonts-dejavu-core \
      sway grim weston libgl1-mesa-dri libegl1 mesa-vulkan-drivers \
      feh imv nsxiv geeqie gthumb eog loupe gwenview nomacs swayimg ristretto viewnior \
      adwaita-icon-theme librsvg2-common webp-pixbuf-loader \
    && rm -rf /var/lib/apt/lists/*

# Para compilar contra una glibc vieja (2.28), y que así funcione en casi cualquier distribución.
FROM almalinux:10@sha256:ccf217024b3d5e268cc208d1edb384a1edee6359370cf6ea1ecbc42254e57375 AS compilar
RUN dnf install -y --enablerepo=powertools gcc gcc-c++ cmake make nasm && dnf clean all
COPY --from=zas-compilar /usr/local/rustup /usr/local/rustup
COPY --from=zas-compilar /usr/local/cargo /usr/local/cargo
ENV RUSTUP_HOME=/usr/local/rustup PATH=/usr/local/cargo/bin:/usr/bin:/bin \
    CARGO_HOME=/cache/cargo CARGO_TARGET_DIR=/src/target/linux
WORKDIR /src
