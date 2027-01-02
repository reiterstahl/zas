#!/usr/bin/env bash
# Instala el .deb y abre una foto en un escritorio sin pantalla: tiene que aparecer, entera y con sus colores.
# Uso: tools/linux/probar-paquete.sh dist/zas_VERSION_amd64.deb. Necesita xvfb, xdotool e imagemagick.
set -euo pipefail
sudo=; ((EUID)) && sudo=sudo
$sudo apt-get install -y "$(realpath "$1")" >/dev/null
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT
convert -size 800x600 xc:'#c81e32' "$d/roja.jpg"
convert -size 800x600 xc:'#1e46c8' "$d/azul.png"
cat >"$d/prueba.sh" <<'P'
set -euo pipefail
color() { import -window root -crop 1x1+640+400 -depth 8 rgb:- | od -An -tu1 | xargs; }
# Espera hasta cinco segundos a que el centro de la pantalla sea de ese color, con el margen del JPEG.
esperar() {
  for _ in {1..50}; do
    read -r r g b <<<"$(color)"
    ((r - $1 <= 4 && $1 - r <= 4 && g - $2 <= 4 && $2 - g <= 4 && b - $3 <= 4 && $3 - b <= 4)) && { echo "✔ $4"; return; }
    sleep .1
  done
  echo "✘ $4: en el centro hay $r $g $b"; exit 1
}
zas "$1/azul.png" & p=$!
esperar 30 70 200 "abre un PNG"
xdotool key Right
esperar 200 30 50 "pasa a la foto siguiente, un JPEG"
xdotool key Escape
for _ in {1..50}; do kill -0 $p 2>/dev/null || { echo "✔ se cierra con Esc"; exit; }; sleep .1; done
echo "✘ no se cerró con Esc"; exit 1
P
xvfb-run -a -s "-screen 0 1280x800x24" bash "$d/prueba.sh" "$d"
