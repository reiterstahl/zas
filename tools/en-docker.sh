#!/usr/bin/env bash
# Corre un comando en el entorno de compilación: tools/en-docker.sh cargo test -p zas-nucleo
cd "$(dirname "$0")/.." || exit
exec docker run --rm --memory=3g --cpus="${CPUS:-6}" --user "$(id -u):$(id -g)" \
  -v "$PWD:/src" -v "$PWD/.cache:/cache" zas-compilar "$@"
