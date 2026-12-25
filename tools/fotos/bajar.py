#!/usr/bin/env python3
"""Baja a .cache/fotos las fotos de lista.json, de Wikimedia Commons, y comprueba su suma SHA-1."""
import hashlib, json, pathlib, time, urllib.error, urllib.request

AQUI = pathlib.Path(__file__).resolve().parent
DESTINO = AQUI.parent.parent / ".cache/fotos"
DESTINO.mkdir(parents=True, exist_ok=True)
for i, f in enumerate(json.loads((AQUI / "lista.json").read_text())):
    archivo = DESTINO / f"{i:02}-{f['camara'].replace(' ', '-')}.jpg"
    if archivo.exists():
        continue
    pedido = urllib.request.Request(f["url"], headers={"User-Agent": "zas-photo-tests/1.0"})
    for intento in range(5):
        time.sleep(1.5)  # son un servicio gratuito: sin apuro
        try:
            datos = urllib.request.urlopen(pedido, timeout=60).read()
            break
        except urllib.error.HTTPError as e:
            if e.code != 429:
                raise
            time.sleep(min(int(e.headers.get("Retry-After") or 30), 120))
    else:
        raise SystemExit("Commons no da más cupo; probá más tarde")
    if hashlib.sha1(datos).hexdigest() != f["sha1"]:
        print(f"{archivo.name}: cambió en Commons, se omite")
        continue
    archivo.write_bytes(datos)
print(f"{len(list(DESTINO.glob('*')))} fotos en {DESTINO}")
