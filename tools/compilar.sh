#!/usr/bin/env bash
# Compila Zas para Windows y deja el visor, el medidor y el instalador en dist/. Con --pruebas, corre a la vez pruebas,
# formato y clippy; cada tarea usa su propia carpeta de target, así no se esperan entre sí.
set -uo pipefail
cd "$(dirname "$0")/.."
docker build -q --target compilar -t zas-compilar tools >/dev/null || exit 1
mkdir -p .cache/cargo dist
W=x86_64-pc-windows-gnu
cpus=$(nproc); ((cpus > 3)) && cpus=3
registro=$(mktemp -d)
trap 'rm -rf "$registro"' EXIT

declare -A tareas
lanzar() {
  local nombre=$1; shift
  docker run --rm --memory=2500m --cpus=$cpus --user "$(id -u):$(id -g)" \
    -v "$PWD:/src" -v "$PWD/.cache:/cache" zas-compilar "$@" >"$registro/$nombre" 2>&1 &
  tareas[$nombre]=$!
}
lanzar compilar cargo build --release --target $W -p zas -p medidor
if [[ "${1:-}" == --pruebas ]]; then
  lanzar pruebas cargo test --release -p zas-nucleo
  lanzar clippy cargo clippy --target $W --workspace -- -D warnings
  lanzar formato cargo fmt --all --check
fi
fallo=0
for nombre in "${!tareas[@]}"; do
  if wait "${tareas[$nombre]}"; then echo "✔ $nombre"
  else echo "✘ $nombre"; tail -n "${LINEAS:-60}" "$registro/$nombre"; fallo=1; fi
done
[[ $fallo == 0 ]] || exit 1
cp target/$W/release/{zas,medidor}.exe dist/

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -f dist/Instalar-Zas-*.exe dist/Zas-portable-*.zip # solo queda la versión actual
declare -A tareas=()
lanzar instalador sh -c "python3 tools/licencias.py && makensis -V2 -WX -DVERSION=$version instalador/zas.nsi"
if wait "${tareas[instalador]}"; then echo "✔ instalador"
else echo "✘ instalador"; cat "$registro/instalador"; exit 1; fi
python3 - "$version" <<'PY'
import sys, zipfile
v = sys.argv[1]
with zipfile.ZipFile(f"dist/Zas-portable-{v}.zip", "w", zipfile.ZIP_DEFLATED) as z:
    for origen in ("dist/zas.exe", "dist/medidor.exe", "dist/LICENCIAS.txt", "LICENSE", "docs/LEEME.txt"):
        z.write(origen, f"Zas-{v}/" + origen.split("/")[-1])
PY
ls -l dist/
