#!/usr/bin/env bash
# Prueba de humo con Wine: que la ventana muestre la foto y que el medidor la detecte.
# Los tiempos de Wine no dicen nada sobre Windows. Deja capturas y registros en la carpeta indicada.
set -uo pipefail
cd "$(dirname "$0")/.."
docker build -q --target probar -t zas-probar tools >/dev/null || exit 1
salida=$(realpath -m "${1:-.cache/humo}"); mkdir -p "$salida"
correr() {
  local nombre=$1 orden=$2
  timeout 100 docker run --rm --memory=1500m --cpus=2 --user "$(id -u):$(id -g)" -e HOME=/tmp/casa \
    -e WINEDEBUG=-all -v "$PWD/dist:/dist:ro" -v "$PWD/muestras:/muestras:ro" -v "$salida:/salida" \
    zas-probar bash -c 'mkdir -p $HOME && cp /dist/*.exe /tmp/ && cd /tmp &&
      (Xvfb :9 -screen 0 1920x1080x24 >/dev/null 2>&1 &) ; export DISPLAY=:9; sleep 1; wineboot -i >/dev/null 2>&1
      '"$orden" >"$salida/$nombre.txt" 2>&1
  echo "$nombre: código $?"
}
for p in gdi d3d11; do
  correr "zas-$p" "wine zas.exe --pintor $p --tiempos 'Z:\\salida\\etapas-$p.txt' 'Z:\\muestras\\zas-24mp.jpg'
    (wine zas.exe --pintor $p 'Z:\\muestras\\zas-24mp.jpg' &) ; sleep 5; import -window root /salida/zas-$p.png
    ventanas() { xdotool search --name '^Zas\$' 2>/dev/null | wc -l; }
    [ \$(ventanas) = 1 ] || { echo 'no quedó abierto'; exit 1; }
    xdotool key Escape; sleep 1
    [ \$(ventanas) = 0 ] || { echo 'Esc no cierra'; exit 1; }
    echo 'abre y Esc cierra'" &
done
correr medidor "wine medidor.exe --corridas 2; cp -r resultados /salida/" &
wait
# El código de salida de las tareas en segundo plano se pierde: vale lo que quedó escrito.
for p in gdi d3d11; do
  grep -q 'abre y Esc cierra' "$salida/zas-$p.txt" || { cat "$salida/zas-$p.txt"; exit 1; }
done
grep -q 'Guardado en' "$salida/medidor.txt" && ! grep -q 'no apareció' "$salida/medidor.txt"
