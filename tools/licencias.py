"""Reúne en un archivo las licencias de todo lo que va dentro de zas.exe. Corre en zas-compilar."""

import pathlib
import subprocess
import sys

OBJETIVO = "x86_64-pc-windows-gnu"
registro = next(pathlib.Path("/cache/cargo/registry/src").iterdir())
arbol = subprocess.run(
    ["cargo", "tree", "--locked", "-p", "zas", "--target", OBJETIVO, "-e", "normal",
     "--prefix", "none", "--format", "{p}|{l}"],
    check=True, capture_output=True, text=True,
).stdout
paquetes = sorted({linea.replace(" (*)", "") for linea in arbol.splitlines() if linea})

partes = ["Zas es software libre, bajo la licencia GPL-3.0 (ver LICENSE).\n"
          "Zas is free software under the GPL-3.0 license (see LICENSE).\n",
          "Zas incluye las siguientes bibliotecas de código abierto.\n"
          "Zas includes the following open source libraries.\n"]
textos: dict[str, list[str]] = {}
for p in paquetes:
    nombre, licencia = p.split("|")
    if nombre.startswith("zas"):
        continue
    crate, version = nombre.split(" ")[:2]
    partes.append(f"  {crate} {version[1:]}  ({licencia})")
    carpeta = registro / f"{crate}-{version[1:]}"
    archivos = [a for a in carpeta.iterdir()
                if a.is_file() and a.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "UNLICENSE"))]
    if crate == "libwebp-sys":
        archivos += [carpeta / "vendor" / n for n in ("COPYING", "PATENTS")]
    if crate == "turbojpeg-sys":
        # Dentro va el código C de libjpeg-turbo, con sus propias condiciones.
        c = [a for n in ("LICENSE.md", "README.ijg") for a in carpeta.rglob(n)]
        if len(c) < 2:
            sys.exit("faltan las licencias de libjpeg-turbo")
        archivos += c
    if not archivos and "MIT" not in licencia:
        sys.exit(f"{crate}: sin archivo de licencia")
    for a in archivos:
        textos.setdefault(a.read_text("utf-8", "replace").strip(), []).append(f"{crate}: {a.name}")

for texto, usos in textos.items():
    partes.append("\n" + "=" * 90 + "\n" + "\n".join(usos) + "\n" + "=" * 90 + "\n\n" + texto)
pathlib.Path("dist/LICENCIAS.txt").write_text(
    "\n".join(partes) + "\n", encoding="utf-8-sig", newline="\r\n")
print(f"{len(paquetes) - 2} bibliotecas, {len(textos)} textos de licencia")
