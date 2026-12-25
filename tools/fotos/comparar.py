#!/usr/bin/env python3
"""Compara lo que muestra Zas con lo que decodifica Pillow, un programa independiente: tamaño,
orientación, colores y perfiles. Uso: comparar.py programa-volcar foto... Necesita numpy y Pillow."""
import io, pathlib, subprocess, sys
import numpy as np
from PIL import Image, ImageCms, ImageFile, ImageOps

Image.MAX_IMAGE_PIXELS = None
ImageFile.LOAD_TRUNCATED_IMAGES = True
SRGB = ImageCms.createProfile("sRGB")


def referencia(ruta):
    i = Image.open(ruta)
    icc = i.info.get("icc_profile")
    i = ImageOps.exif_transpose(i)
    if icc and i.mode in ("RGB", "L", "CMYK"):
        try:
            perfil = ImageCms.ImageCmsProfile(io.BytesIO(icc))
            i = ImageCms.profileToProfile(i, perfil, SRGB, outputMode="RGB")
        except ImageCms.PyCMSError as e:
            print(f"  perfil ilegible en {ruta}: {e}")
    return i.convert("RGB")


def volcadas(programa, rutas, ancho, alto):
    p = subprocess.Popen([programa, str(ancho), str(alto)], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    for r in rutas:
        p.stdin.write(f"{r}\n".encode())
        p.stdin.flush()
        cabeza = p.stdout.readline().decode().split()
        if not cabeza or cabeza[0] == "error":
            yield " ".join(cabeza[1:]) or "se cerró"
            continue
        w, h = map(int, cabeza)
        yield np.frombuffer(p.stdout.read(w * h * 4), np.uint8).reshape(h, w, 4)[:, :, 2::-1]


programa, rutas = sys.argv[1], [pathlib.Path(r) for r in sys.argv[2:]]
fallas = 0
for r, real, pantalla in zip(rutas, volcadas(programa, rutas, 0, 0), volcadas(programa, rutas, 1920, 1080)):
    try:
        ref = referencia(r)
    except Exception as e:
        ref = None
        motivo = type(e).__name__
    if ref is None or isinstance(real, str):
        bien = ref is None and isinstance(real, str)
        print(f"{'ok' if bien else 'FALLA'}: {r.name}: Zas {real if isinstance(real, str) else 'la abre'}, Pillow {'la abre' if ref else motivo}")
        fallas += not bien
        continue
    if (real.shape[1], real.shape[0]) != ref.size:
        print(f"FALLA: {r.name}: mide {real.shape[1]}×{real.shape[0]} y es {ref.size}")
        fallas += 1
        continue
    d = np.abs(real.astype(np.int16) - np.asarray(ref, np.int16))
    chica = np.asarray(ref.resize((pantalla.shape[1], pantalla.shape[0]), Image.BILINEAR), np.int16)
    e = np.abs(pantalla.astype(np.int16) - chica)
    bien = d.mean() < 1 and np.percentile(d, 99.9) <= 6 and e.mean() < 2.5
    fallas += not bien
    print(f"{'ok' if bien else 'FALLA'}: {r.name}: {ref.size[0]}×{ref.size[1]}, diferencia media {d.mean():.2f}, 99,9 % ≤ {np.percentile(d, 99.9):.0f}, máxima {d.max()}; en pantalla {e.mean():.2f}")
print(f"{len(rutas)} fotos, {fallas} con diferencias")
sys.exit(bool(fallas))
