# Un escritorio Linux sin pantalla, con otros visores, para comparar y probar Zas.
FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
RUN apt-get update && apt-get install -y --no-install-recommends \
      xvfb openbox xdotool imagemagick x11-utils dbus dbus-x11 fonts-dejavu-core \
      sway grim weston libgl1-mesa-dri libegl1 mesa-vulkan-drivers \
      feh imv nsxiv geeqie gthumb eog loupe gwenview nomacs swayimg ristretto viewnior \
      adwaita-icon-theme librsvg2-common webp-pixbuf-loader \
    && rm -rf /var/lib/apt/lists/*
