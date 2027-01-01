"""Sube un paquete ya probado a la Microsoft Store con msstore, la herramienta de Microsoft.

Uso: python tools/subir-tienda.py comprobar
     python tools/subir-tienda.py borrador|enviar <paquete.msix>
«comprobar» solo mira. «borrador» deja el envío listo en Partner Center, sin mandarlo. «enviar» además lo manda a certificar.
La descripción, las características y las novedades salen de tienda/ficha; lo demás queda como estaba.

En GitHub se conecta sin clave: Microsoft confía en el entorno «tienda» de este repositorio. En otro lado, msstore ya tiene
que estar conectada.
"""

import importlib.util
import json
import os
import re
import subprocess
import sys
import tempfile
import urllib.request
from pathlib import Path

ID = "9NP0B3XFZH30"
modo, paquetes = sys.argv[1], sys.argv[2:]
assert (modo, len(paquetes)) in {("comprobar", 0), ("borrador", 1), ("enviar", 1)}, __doc__
e = importlib.util.spec_from_file_location("ficha", Path(__file__).parent / "ficha-tienda.py")
ficha = importlib.util.module_from_spec(e)
e.loader.exec_module(ficha)


EN_GITHUB = "ACTIONS_ID_TOKEN_REQUEST_URL" in os.environ


def pase():
    """El que GitHub firma para este trabajo. Dura unos minutos, así que se pide uno para cada orden."""
    r = urllib.request.Request(os.environ["ACTIONS_ID_TOKEN_REQUEST_URL"] + "&audience=api://AzureADTokenExchange",
                               headers={"Authorization": "bearer " + os.environ["ACTIONS_ID_TOKEN_REQUEST_TOKEN"]})
    with urllib.request.urlopen(r, timeout=30) as f:
        p = json.load(f)["value"]
    print(f"::add-mask::{p}", flush=True)
    return p


def msstore(*orden, mostrar=True):
    if EN_GITHUB:
        os.environ["MSSTORE_CLIENT_ASSERTION"] = pase()
    r = subprocess.run(["msstore", *orden], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", errors="replace")
    # El registro es público, y la dirección para subir archivos lleva una clave adentro.
    limpio = re.sub(r"https?://\S*(?:sig=|blob\.core)\S*", "(dirección oculta)", r.stdout)
    if r.returncode:
        sys.exit(f"msstore {' '.join(orden[:2])} salió con {r.returncode}\n{limpio}")
    if mostrar:
        print(limpio.strip(), flush=True)
    return r.stdout


def clave(d, nombre):
    """Cómo se escribe `nombre` en `d`: la herramienta puede usar mayúsculas distintas."""
    return next((k for k in d if k.lower() == nombre.lower()), nombre)


def leer(d, *camino):
    for n in camino:
        d = d.get(clave(d, n)) or {}
    return d


def envio():
    s = msstore("submission", "get", ID, mostrar=False)
    return json.JSONDecoder().raw_decode(s, s.index("{"))[0]


def resumen(d):
    print(f"Estado: {leer(d, 'Status')}")
    for p in leer(d, "ApplicationPackages"):
        print(f"  paquete {leer(p, 'FileName')} · versión {leer(p, 'Version') or 'sin leer todavía'} · {leer(p, 'FileStatus')}")
    for idioma, f in leer(d, "Listings").items():
        print(f"  novedades en {idioma}: {leer(f, 'BaseListing', 'ReleaseNotes') or 'ninguna'}")


if EN_GITHUB:
    msstore("reconfigure", "--tenantId", os.environ["TENANT"], "--sellerId", os.environ["VENDEDOR"],
            "--clientId", os.environ["CLIENTE"], "--clientAssertion", mostrar=False)
    print("Conectado, sin clave.")
actual = envio()
resumen(actual)
if modo == "comprobar":
    sys.exit()

msstore("publish", str(Path(paquetes[0]).resolve()), "--appId", ID, "--noCommit", "--replacePackages", "--uploadTimeout", "600")
nuevo = envio()
fichas = leer(nuevo, "Listings")
assert set(ficha.IDIOMAS) <= {i.lower() for i in fichas}, f"la ficha está en {list(fichas)}"
for idioma, archivo in ficha.IDIOMAS.items():
    textos, base = ficha.leer(archivo), leer(fichas, idioma, "BaseListing")
    for campo in "Description", "ReleaseNotes":
        base[clave(base, campo)] = textos[campo]
    base[clave(base, "Features")] = [t for c, t in textos.items() if c.startswith("Feature")]
with tempfile.TemporaryDirectory() as t:
    a = Path(t, "envio.json")
    a.write_text(json.dumps(nuevo, ensure_ascii=False), "utf-8")
    msstore("submission", "update", ID, "--payload", str(a), mostrar=False)

nuevo = envio()
print("\nComo quedó:")
resumen(nuevo)
nombres = [Path(leer(p, "FileName")).name for p in leer(nuevo, "ApplicationPackages") if leer(p, "FileStatus") != "PendingDelete"]
assert nombres == [Path(paquetes[0]).name], f"el envío tiene que llevar solo el paquete nuevo, y lleva {nombres}"
for idioma, archivo in ficha.IDIOMAS.items():
    assert leer(nuevo, "Listings", idioma, "BaseListing", "ReleaseNotes") == ficha.leer(archivo)["ReleaseNotes"], f"novedades en {idioma}"
if modo == "enviar":
    msstore("submission", "publish", ID)
    print("Mandado a certificar.")
else:
    print("Quedó en borrador: todavía no se mandó.")
