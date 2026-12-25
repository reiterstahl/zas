#!/usr/bin/env bash
# Prueba el núcleo con archivos al azar: tools/fuzz.sh [segundos] [blanco...]. Los blancos corren a la vez.
# Un archivo que hace fallar a Zas queda en fuzz/artifacts/.
set -uo pipefail
cd "$(dirname "$0")/.."
segundos=${1:-60}; shift
blancos=("$@"); ((${#blancos[@]})) || blancos=(jpeg abrir animacion metadatos)
docker build -q --target fuzz -t zas-fuzz tools >/dev/null || exit 1
mkdir -p .cache/cargo .cache/fuzz fuzz/artifacts
en() { docker run --rm --memory=3g --cpus="${CPUS:-2}" --user "$(id -u):$(id -g)" -v "$PWD:/src" -v "$PWD/.cache:/cache" -w /src zas-fuzz "$@"; }
CPUS=${CPUS_COMPILAR:-6} en cargo +nightly fuzz build --release || exit 1
pids=()
for b in "${blancos[@]}"; do
  mkdir -p ".cache/fuzz/$b"
  en cargo +nightly fuzz run --release "$b" "/cache/fuzz/$b" "/src/fuzz/semillas/$b" -- -max_total_time="$segundos" \
    -timeout=20 -rss_limit_mb=2500 -max_len=65536 -print_final_stats=1 >".cache/fuzz/$b.txt" 2>&1 &
  pids+=($!)
done
fallo=0
for i in "${!blancos[@]}"; do
  b=${blancos[$i]}
  if wait "${pids[$i]}"; then echo "✔ $b: $(sed -n 's/^Done \([0-9]*\) runs.*/\1/p' ".cache/fuzz/$b.txt") archivos, $(ls ".cache/fuzz/$b" | wc -l) casos distintos"
  else echo "✘ $b"; grep -aE 'panicked|ERROR|SUMMARY|Test unit|assert|^thread' ".cache/fuzz/$b.txt" | head -12; fallo=1; fi
done
exit $fallo
