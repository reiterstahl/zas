"""Llena la ficha de la Microsoft Store con los textos de tienda/ficha y las capturas, lista para «Import folder».

Uso: python3 tools/ficha-tienda.py <CSV de «Export listing»> <carpeta de las capturas> <carpeta que se importa>
Las capturas son las que deja el trabajo Tienda: es-1.png a es-4.png, y lo mismo con en-.
"""

import csv
import re
import shutil
import sys
from pathlib import Path

FICHA = Path(__file__).parent.parent / "tienda/ficha"
IDIOMAS = {"en-us": "en", "es": "es"}
SECCIONES = ("Title", "ShortDescription", "Description", "Feature", "SearchTerm", "DesktopScreenshotCaption", "ReleaseNotes")
LARGOS = {"ShortDescription": 270, "Description": 10000, "Feature": 200, "SearchTerm": 30, "DesktopScreenshotCaption": 200, "ReleaseNotes": 1500}
LICENCIA = ("Zas is free software, licensed under the GNU General Public License v3.0: "
            "https://github.com/reiterstahl/zas/blob/main/LICENSE")


def leer(idioma):
    """Las secciones de la ficha van siempre en el orden de SECCIONES."""
    partes = re.split(r"^## .*\n", (FICHA / f"{idioma}.md").read_text("utf-8"), flags=re.M)[1:]
    assert len(partes) == len(SECCIONES), f"{idioma}.md: {len(partes)} secciones"
    s = dict(zip(SECCIONES, (p.strip() for p in partes)))
    campos = {k: s[k] for k in ("Title", "ShortDescription", "Description", "ReleaseNotes")}
    for nombre, lista in (("Feature", re.findall(r"^- (.*)$", s["Feature"], re.M)), ("SearchTerm", s["SearchTerm"].split(", ")),
                          ("DesktopScreenshotCaption", re.findall(r"^- (.*)$", s["DesktopScreenshotCaption"], re.M))):
        campos |= {f"{nombre}{i}": t for i, t in enumerate(lista, 1)}
    for campo, texto in campos.items():
        assert texto and len(texto) <= LARGOS.get(campo.rstrip("0123456789"), 10000), f"{idioma}: {campo} mide {len(texto)}"
    assert len(set(s["SearchTerm"].replace(",", "").split())) <= 21
    return campos


if __name__ == "__main__":
    exportado, capturas, salida = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
    salida.mkdir(parents=True)
    fichas = {"default": {"AdditionalLicenseTerms": LICENCIA, "StoreLogo300x300": f"{salida.name}/icono.png"}}
    shutil.copy(FICHA / "icono.png", salida)
    for columna, idioma in IDIOMAS.items():
        fichas[columna] = leer(idioma)
        fotos = sorted(capturas.glob(f"{idioma}-[1-9].png"))
        assert len(fotos) == sum(c.startswith("DesktopScreenshotCaption") for c in fichas[columna]), fotos
        for i, f in enumerate(fotos, 1):
            shutil.copy(f, salida)
            fichas[columna][f"DesktopScreenshot{i}"] = f"{salida.name}/{f.name}"

    filas = list(csv.reader(exportado.open(encoding="utf-8-sig", newline="")))
    assert filas[0][:4] == ["Field", "ID", "Type (Type)", "default"], filas[0]
    columnas = filas[0] + [c for c in fichas if c not in filas[0]]
    faltan = {c for f in fichas.values() for c in f} - {f[0] for f in filas}
    assert not faltan, f"el CSV no tiene {faltan}"
    with (salida / "ficha.csv").open("w", encoding="utf-8-sig", newline="") as a:
        w = csv.writer(a)
        w.writerow(columnas)
        for f in filas[1:]:
            f += [""] * (len(columnas) - len(f))
            w.writerow(f[:3] + [fichas.get(c, {}).get(f[0], v) for c, v in zip(columnas[3:], f[3:])])
