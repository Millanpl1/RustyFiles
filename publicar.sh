#!/bin/bash
# Compila la version que diga Cargo.toml y la publica en GitHub, con lo que cuente novedades.txt.
# Lo corre el boton de .github/workflows/publicar.yml
set -euo pipefail
cd "$(dirname "$0")"
repo=${EXPLORADOR_REPO:-Millanpl1/RustyFiles}
v=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mapfile -t trae < <(grep -v '^ *$' novedades.txt)
[ ${#trae[@]} -gt 0 ] || { echo "Falta decir que trae"; exit 1; }
! gh release view "v$v" --repo "$repo" > /dev/null 2>&1 || { echo "La $v ya esta publicada: sube el numero en Cargo.toml"; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "Hay cambios sin guardar en git"; exit 1; }
git fetch -q origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || { echo "Falta subir los cambios"; exit 1; }
cargo build --release --target x86_64-pc-windows-gnu --target-dir target/win
d=entrega/v$v; mkdir -p "$d"
cp target/win/x86_64-pc-windows-gnu/release/explorador.exe "$d/Explorador.exe"
{
  echo "version=$v"
  echo "archivo=Explorador.exe"
  echo "tam=$(stat -c %s "$d/Explorador.exe")"
  echo "sha256=$(sha256sum "$d/Explorador.exe" | cut -d' ' -f1)"
  for n in "${trae[@]}"; do echo "nuevo=$n"; done
} > "$d/version.txt"
printf -- '- %s\n' "${trae[@]}" > "$d/notas.md"
# Primero como borrador: asi nadie ve la version con los archivos a medias.
gh release create "v$v" "$d/Explorador.exe" "$d/version.txt" --repo "$repo" --target "$(git rev-parse HEAD)" --title "Explorador $v" --notes-file "$d/notas.md" --draft
gh release edit "v$v" --repo "$repo" --draft=false --latest
echo "Publicada la $v"
