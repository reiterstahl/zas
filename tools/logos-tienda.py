"""Dibuja los logos de la Microsoft Store, en tienda/, con la geometría de arte/zas-icono.svg."""
from pathlib import Path

from PIL import Image, ImageDraw

X = 8  # se dibuja más grande y se achica, para suavizar los bordes


def icono(lado):
    n = lado * X
    i = Image.new("RGBA", (n, n))
    d = ImageDraw.Draw(i)
    d.rounded_rectangle([0, 0, n - 1, n - 1], n * 56 / 248, "#16181D")
    k = 1.3 * n / 248  # el SVG dibuja su cuadro en 248 de 256

    def punto(x, y):
        return n / 2 + (x - 176) * k, n / 2 + (y - 62) * k

    def disco(r, color):
        (x, y), r = punto(176, 62), r * k
        d.ellipse([x - r, y - r, x + r, y + r], color)

    disco(48 + 14, "#FFFFFF")
    disco(48 - 14, "#16181D")
    (x, arriba), (_, abajo) = punto(224, 0), punto(224, 124)
    d.rectangle([x - 14 * k, arriba, x + 14 * k, abajo], "#FFFFFF")
    disco(17, "#FF4F2E")
    return i.resize((lado, lado), Image.LANCZOS)


def con_aire(lado, aire):
    i = Image.new("RGBA", (lado, lado))
    i.paste(icono(lado - 2 * aire), (aire, aire))
    return i


# Windows elige por el nombre: «scale» es para los mosaicos y las listas, «targetsize» para la barra de tareas y el
# Explorador, y «unplated» quiere decir sin un cuadro de color detrás. Solo el mosaico lleva aire alrededor.
logos = Path("tienda/logos")
logos.mkdir(parents=True, exist_ok=True)
for escala in (100, 125, 150, 200, 400):
    for nombre, lado, aire in (("StoreLogo", 50, 0), ("Square44x44Logo", 44, 0), ("Square150x150Logo", 150, 27)):
        foto = con_aire(round(lado * escala / 100), round(aire * escala / 100))
        foto.save(logos / f"{nombre}.scale-{escala}.png", optimize=True)
for lado in (16, 20, 24, 32, 40, 48, 64, 256):
    for placa in ("", "_altform-unplated", "_altform-lightunplated"):
        icono(lado).save(logos / f"Square44x44Logo.targetsize-{lado}{placa}.png", optimize=True)
icono(300).save("tienda/ficha/icono.png", optimize=True)
