#!/usr/bin/env bash
# Mide Zas contra otros visores en un escritorio Linux sin pantalla. Sirve para comparar versiones, no para publicar:
# sin tarjeta gráfica, los visores que la usan salen perjudicados. Uso: tools/linux/medir.sh [corridas] [ancho x alto]
set -euo pipefail
cd "$(dirname "$0")/../.."
tools/en-docker.sh cargo build --release --locked -p zas-linux
[ -f muestras/zas-24mp.jpg ] || tools/en-docker.sh cargo run --release --locked -q -p medidor -- muestras
docker build -q --target probar -t zas-linux-probar tools/linux >/dev/null
salida=.cache/linux; mkdir -p "$salida"
# dbus no arranca si el usuario no figura en la lista del contenedor.
echo "zas:x:$(id -u):$(id -g):zas:/tmp/casa:/bin/bash" >"$salida/passwd"
docker run --rm --init --memory=3g --cpus=8 --shm-size=1g --user "$(id -u):$(id -g)" \
  -v "$PWD/$salida/passwd:/etc/passwd:ro" -v "$PWD/target/release:/zas:ro" -v "$PWD/muestras:/muestras:ro" \
  -v "$(realpath "$salida"):/salida" zas-linux-probar bash -c '
    export HOME=/tmp/casa LIBGL_ALWAYS_SOFTWARE=1 DISPLAY=:9; mkdir -p $HOME/.config
    Xvfb :9 -screen 0 '"${2:-1920x1080}"'x24 >/dev/null 2>&1 & sleep 1; openbox >/dev/null 2>&1 & sleep 1
    # De paso: una foto chica, donde pesa más arrancar que decodificar.
    convert /muestras/zas-24mp.jpg -resize 1600x -quality 88 /tmp/foto-2mp.jpg
    exec dbus-run-session -- /zas/medir-linux '"${1:-5}"' /salida "Zas=/zas/zas-linux --x11" feh=feh "feh -F=feh -F" nsxiv=nsxiv \
      "nsxiv -f=nsxiv -f" imv=imv-x11 geeqie=geeqie gthumb=gthumb eog=eog gwenview=gwenview ristretto=ristretto \
      viewnior=viewnior /muestras/zas-24mp.jpg /tmp/foto-2mp.jpg' 2>/dev/null
