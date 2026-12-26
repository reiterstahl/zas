"""Dibuja arte/zas.icns con la geometría de arte/zas-icono.svg y el margen que usan los iconos de macOS."""
from PIL import Image, ImageDraw

LADO, MARGEN, X = 1024, 100, 4  # X: se dibuja más grande y se achica, para suavizar los bordes
i = Image.new("RGBA", (LADO * X, LADO * X))
d = ImageDraw.Draw(i)
caja = LADO - 2 * MARGEN
d.rounded_rectangle([MARGEN * X, MARGEN * X, (LADO - MARGEN) * X, (LADO - MARGEN) * X], caja * 0.2257 * X, "#16181D")
k = 1.3 * caja / 248 * X  # el SVG dibuja su cuadro en 248 de 256


def punto(x, y):
    return LADO * X / 2 + (x - 176) * k, LADO * X / 2 + (y - 62) * k


def disco(r, color):
    (x, y), r = punto(176, 62), r * k
    d.ellipse([x - r, y - r, x + r, y + r], color)


disco(48 + 14, "#FFFFFF")
disco(48 - 14, "#16181D")
(x, y0), (_, y1) = punto(224, 0), punto(224, 124)
d.rectangle([x - 14 * k, y0, x + 14 * k, y1], "#FFFFFF")
disco(17, "#FF4F2E")
i.resize((LADO, LADO), Image.LANCZOS).save("arte/zas.icns")
