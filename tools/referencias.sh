#!/usr/bin/env bash
# Baja las versiones contra las que se mide la nueva: DESTINO/anterior y DESTINO/estable.
# La anterior es el último commit de la rama que GitHub ya compiló; en un PR, su base.
set -euo pipefail
destino=$1
mkdir -p "$destino/anterior" "$destino/estable"
bajo=$(mktemp -d)

gh release download -R "$GITHUB_REPOSITORY" -p 'Zas-portable-*.zip' -D "$bajo"
python -m zipfile -e "$bajo"/Zas-portable-*.zip "$bajo/estable"
cp "$bajo"/estable/*/zas.exe "$destino/estable/"

gh api "repos/$GITHUB_REPOSITORY/actions/artifacts?name=zas&per_page=100" \
  --jq '.artifacts[] | select(.expired | not) | "\(.workflow_run.head_sha) \(.workflow_run.id)"' > "$bajo/compiladas"
for sha in $(git log --first-parent --skip 1 --format=%H); do
  corrida=$(awk -v s="$sha" '$1 == s { print $2; exit }' "$bajo/compiladas")
  if [ -n "$corrida" ]; then
    gh run download "$corrida" -R "$GITHUB_REPOSITORY" -n zas -D "$bajo/anterior"
    cp "$bajo/anterior/zas.exe" "$destino/anterior/"
    echo "Anterior: $sha"
    exit
  fi
done
echo "::warning::No quedó ninguna versión anterior compilada: se compara solo con la estable."
cp "$destino/estable/zas.exe" "$destino/anterior/"
