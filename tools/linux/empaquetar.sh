#!/usr/bin/env bash
# Compila Zas para Linux y deja en dist/ un .deb y un .tar.gz, que se descomprime donde uno quiera.
set -euo pipefail
cd "$(dirname "$0")/../.."
docker build -q --target compilar -t zas-compilar tools >/dev/null
docker build -q --target compilar -t zas-linux-compilar tools/linux >/dev/null
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p .cache/cargo dist
en() {
  docker run --rm --memory=3g --cpus="${CPUS:-4}" --user "$(id -u):$(id -g)" \
    -v "$PWD:/src" -v "${CACHE:-$PWD/.cache}:/cache" -e VERSION="$version" -e SOURCE_DATE_EPOCH="$(git log -1 --format=%ct)" "$@"
}
en zas-linux-compilar cargo build --locked --release -p zas-linux
en zas-compilar bash -euo pipefail -c '
    python3 tools/licencias.py zas-linux x86_64-unknown-linux-gnu /tmp/LICENCIAS.txt
    r=/tmp/zas-$VERSION; mkdir -p $r/{bin,share/{applications,doc/zas,icons/hicolor/scalable/apps}}
    install -m755 target/linux/release/zas-linux $r/bin/zas
    install -m644 tools/linux/zas.desktop $r/share/applications/
    install -m644 arte/zas-icono.svg $r/share/icons/hicolor/scalable/apps/zas.svg
    install -m644 LICENSE /tmp/LICENCIAS.txt $r/share/doc/zas/
    # Los que no usan el dibujo toman los del ícono de Windows.
    python3 - $r/share/icons/hicolor <<PY
import pathlib, struct, sys
d = pathlib.Path("arte/zas.ico").read_bytes()
for i in range(struct.unpack("<H", d[4:6])[0]):
    lado, _, _, _, _, _, largo, desde = struct.unpack("<BBBBHHII", d[6 + 16 * i:22 + 16 * i])
    png = d[desde:desde + largo]
    if png.startswith(b"\x89PNG"):
        lado = lado or 256
        a = pathlib.Path(sys.argv[1], f"{lado}x{lado}/apps/zas.png")
        a.parent.mkdir(parents=True)
        a.write_bytes(png)
PY
    tar -C /tmp --owner=0 --group=0 --sort=name --mtime=@$SOURCE_DATE_EPOCH -czf dist/Zas-linux-$VERSION-x86_64.tar.gz zas-$VERSION

    mkdir -p /tmp/deb/DEBIAN; cp -r $r /tmp/deb/usr
    mv /tmp/deb/usr/share/doc/zas/LICENCIAS.txt /tmp/deb/usr/share/doc/zas/copyright
    rm /tmp/deb/usr/share/doc/zas/LICENSE
    printf "%s\n" "Package: zas" "Version: $VERSION" "Architecture: amd64" "Section: graphics" "Priority: optional" \
      "Maintainer: Zas <reiterstahl@users.noreply.github.com>" "Homepage: https://zas.centeran.com" \
      "Installed-Size: $(du -sk /tmp/deb/usr | cut -f1)" "Depends: libc6 (>= 2.28), libgcc-s1" \
      "Recommends: libheif1, libheif-plugin-libde265, xdg-desktop-portal, xdg-utils, fonts-dejavu-core | fonts-noto-core" \
      "Description: very fast image viewer" \
      " Opens JPEG, PNG, WebP, GIF, BMP, HEIC, AVIF and SVG images in the blink of an eye," \
      " on Wayland and X11. It never connects to the Internet." > /tmp/deb/DEBIAN/control
    chmod -R u=rwX,go=rX /tmp/deb
    dpkg-deb --root-owner-group -Zxz --build /tmp/deb dist/zas_${VERSION}_amd64.deb >/dev/null
    objdump -T $r/bin/zas | grep -o "GLIBC_[0-9.]*" | sort -Vu | tail -1
  '
ls -l dist/zas_"$version"_amd64.deb dist/Zas-linux-"$version"-x86_64.tar.gz
