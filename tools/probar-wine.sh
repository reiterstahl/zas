#!/usr/bin/env bash
# Prueba de humo con Wine: usa el visor como una persona y guarda capturas para revisar.
# Los tiempos de Wine no dicen nada sobre Windows. Uso: [ESCENAS="zoom galeria"] probar-wine.sh [carpeta]
set -uo pipefail
cd "$(dirname "$0")/.."
docker build -q --target probar -t zas-probar tools >/dev/null || exit 1
salida=$(realpath -m "${1:-.cache/humo}"); mkdir -p "$salida"
en_wine() {
  local nombre=$1 orden=$2
  timeout -k 5 75 docker run --rm --init --memory=1500m --cpus=2 --user "$(id -u):$(id -g)" -e HOME=/tmp/casa \
    -e WINEDEBUG=-all,+debugstr -v "$PWD/dist:/dist:ro" -v "$PWD/muestras:/muestras:ro" -v "$salida:/salida" \
    -v "$PWD/tools:/tools:ro" zas-probar bash -c '
      mkdir -p $HOME; cp /dist/{zas,medidor}.exe /tmp/; cp /dist/Instalar-Zas-*.exe /tmp/instalar.exe; cd /tmp
      (Xvfb :9 -screen 0 1920x1080x24 >/dev/null 2>&1 &); export DISPLAY=:9; sleep 1
      wineboot -i >/dev/null 2>&1; wine reg add "HKCU\\Software\\Wine\\WineDbg" /v ShowCrashDialog /t REG_DWORD /d 0 /f >/dev/null 2>&1; . /tools/escenas.sh; reabre; '"$orden" >"$salida/$nombre.txt" 2>&1
}
# De a tres: cada una levanta su propio Wine y dibuja con el procesador.
read -ra escenas <<<"${ESCENAS:-galeria zoom bienvenida mediciones apertura instalador ventana formatos vaiven girar salir}"
for ((i = 0; i < ${#escenas[@]}; i += 3)); do
  for e in "${escenas[@]:i:3}"; do rm -f "$salida/$e.txt"; en_wine "$e" "$e" & done
  wait
done
fallo=0
for e in "${escenas[@]}"; do
  if grep -q '^LISTO$' "$salida/$e.txt" && ! grep -q '^FALLA' "$salida/$e.txt"; then echo "✔ $e"
  else echo "✘ $e"; cat "$salida/$e.txt"; fallo=1; fi
done
exit $fallo
