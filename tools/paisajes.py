"""Dibuja las fotos de ejemplo de la ficha de la Microsoft Store, en tienda/paisajes/. Siempre salen iguales."""
from pathlib import Path

import numpy as np
from PIL import Image

W, H = 2700, 1800
X, Y = np.meshgrid(np.linspace(0, 1.5, W, dtype="f4"), np.linspace(0, 1, H, dtype="f4"))


def rgb(c):
    return np.array([int(c[i : i + 2], 16) for i in (1, 3, 5)], "f4")


def degradado(*paradas):
    altos = [p for p, _ in paradas]
    canales = np.array([rgb(c) for _, c in paradas])
    columna = np.stack([np.interp(Y[:, 0], altos, canales[:, i]) for i in range(3)], 1)
    return np.repeat(columna[:, None], W, 1).astype("f4")


def mezclar(foto, color, cuanto):
    foto += (rgb(color) - foto) * cuanto[..., None]


def estrellas(foto, azar, n, hasta):
    for _ in range(n):
        x, y, r = azar.integers(4, W - 4), int(azar.random() ** 1.5 * hasta * H) + 4, azar.uniform(0.6, 1.9)
        dy, dx = np.mgrid[-3:4, -3:4]
        luz = np.clip(r + 0.5 - np.hypot(dx, dy), 0, 1) * azar.uniform(0.35, 1)
        zona = foto[y - 3 : y + 4, x - 3 : x + 4]
        zona += (255 - zona) * luz[..., None]


def cresta(azar, base, alto, detalle):
    """El perfil de una sierra: una suma de ondas cada vez más chicas."""
    x, y = X[0], np.full(W, base, "f4")
    for i in range(7):
        f = detalle * 1.9**i
        y -= alto / 1.75**i * np.sin(x * f * 6.28 + azar.uniform(0, 6.28)) * azar.uniform(0.6, 1)
    return y


def pinos(azar, perfil, ancho, cada):
    """Pinos parados sobre un perfil."""
    y = perfil.copy()
    x = 0.0
    while x < W:
        a = ancho * azar.uniform(0.55, 1.25)
        c, medio = int(x), int(a)
        i = np.arange(max(0, c - medio), min(W, c + medio))
        if len(i):
            d = np.abs(i - c) / a
            alto = a * 4.4 / H * azar.uniform(0.85, 1.15)
            # Las ramas: el borde del triángulo baja en escalones.
            escalon = (d * 7) % 1 * 0.07
            y[i] = np.minimum(y[i], perfil[min(c, W - 1)] - alto * np.clip(1 - d * 1.12 + escalon - 0.05, 0, 1) + 0.004)
        x += cada * azar.uniform(0.5, 1.5)
    return y


def tapar(foto, perfil, arriba, abajo, hondo=0.35):
    """Pinta todo lo que queda debajo del perfil, de un color a otro."""
    lejos = Y - perfil[None]
    dentro = np.clip(lejos * H + 0.5, 0, 1)
    t = np.clip(lejos / hondo, 0, 1)[..., None]
    foto += (rgb(arriba) * (1 - t) + rgb(abajo) * t - foto) * dentro[..., None]


def atardecer(azar):
    f = degradado((0, "#1D2452"), (0.3, "#6B3E80"), (0.5, "#E9695F"), (0.66, "#FFC56E"), (1, "#FFDD96"))
    estrellas(f, azar, 220, 0.36)
    d = np.hypot(X - 0.98, Y - 0.56)
    mezclar(f, "#FFD98A", np.exp(-((d / 0.24) ** 2)) * 0.85)
    mezclar(f, "#FFF6DC", np.clip((0.062 - d) * H + 0.5, 0, 1))
    for base, alto, detalle, a, b in ((0.62, 0.045, 0.9, "#C0607B", "#E08A78"), (0.7, 0.055, 1.1, "#8A4676", "#B05F7C"),
                                      (0.79, 0.05, 1.3, "#4F2F63", "#6C3D70"), (0.89, 0.04, 1.6, "#1F1B3B", "#15142B")):
        tapar(f, cresta(azar, base, alto, detalle), a, b)
    return f


def bosque(azar):
    f = degradado((0, "#7FB8B5"), (0.4, "#CFE3CF"), (0.62, "#F7EBCB"), (1, "#F7EBCB"))
    mezclar(f, "#FFFBE8", np.exp(-((np.hypot(X - 0.42, Y - 0.34) / 0.2) ** 2)) * 0.9)
    tapar(f, cresta(azar, 0.46, 0.07, 0.8), "#9CC3B8", "#E3EBD3", 0.22)
    tapar(f, cresta(azar, 0.56, 0.05, 1.0), "#6FA39A", "#CFE0C8", 0.2)
    for base, alto, ancho, a, b in ((0.66, 0.03, 26, "#47807A", "#A9CBB6"), (0.77, 0.03, 44, "#28605F", "#6FA392"),
                                    (0.9, 0.025, 78, "#123F45", "#0A2C33")):
        tapar(f, pinos(azar, cresta(azar, base, alto, 0.9), ancho, ancho * 1.05), a, b, 0.2)
    return f


def luna(azar):
    mar = 0.62
    f = degradado((0, "#070B24"), (0.35, "#17265A"), (mar, "#4C6FA6"), (mar + 0.001, "#27457E"), (1, "#060B22"))
    estrellas(f, azar, 420, 0.55)
    cx, cy = 0.62, 0.27
    d = np.hypot(X - cx, Y - cy)
    mezclar(f, "#A9C6F2", np.exp(-((d / 0.17) ** 2)) * 0.55)
    mezclar(f, "#F4F1E4", np.clip((0.078 - d) * H + 0.5, 0, 1))
    for x, y, r in ((-0.028, -0.02, 0.017), (0.02, 0.012, 0.024), (-0.012, 0.036, 0.012), (0.035, -0.032, 0.01)):
        mezclar(f, "#DAD7CB", np.clip((r - np.hypot(X - cx - x, Y - cy - y)) * H / 6 + 0.5, 0, 1) * 0.8)
    isla = cresta(azar, mar - 0.02, 0.035, 0.7) + np.clip(np.abs(X[0] - 0.18) - 0.14, 0, 1) * 0.5
    otra = cresta(azar, mar - 0.035, 0.03, 0.9) + np.clip(np.abs(X[0] - 1.33) - 0.13, 0, 1) * 0.5
    cielo = np.clip((mar - Y) * H + 0.5, 0, 1)
    for perfil, color in ((isla, "#1B2D5C"), (otra, "#22376B")):
        mezclar(f, color, np.clip((Y - perfil) * H + 0.5, 0, 1) * cielo)
    # El reflejo: rayitas que se abren y se apagan al acercarse.
    for _ in range(900):
        t = azar.random() ** 1.4
        y, ancho = mar + 0.004 + t * (0.99 - mar), 0.012 + 0.05 * t
        x, largo = cx + azar.normal(0, 0.03 + 0.09 * t), ancho * azar.uniform(0.3, 1.2)
        a, b = int((y - 0.004) * H), int((y + 0.004 + 0.004 * t) * H) + 1
        i, j = max(0, int((x - largo) / 1.5 * W)), min(W, int((x + largo) / 1.5 * W))
        if b >= H or j - i < 4:
            continue
        zx = 1 - np.linspace(-1, 1, j - i, dtype="f4") ** 2
        zy = 1 - np.linspace(-1, 1, b - a, dtype="f4") ** 2
        zona = f[a:b, i:j]
        zona += (rgb("#DCE6F5") - zona) * (np.outer(zy, zx) * 0.5 * (1 - 0.55 * t))[..., None]
    return f


carpeta = Path("tienda/paisajes")
carpeta.mkdir(parents=True, exist_ok=True)
for semilla, dibujar in ((4, atardecer), (9, bosque), (6, luna)):
    azar = np.random.default_rng(semilla)
    # Un grano finito, para que los degradados no hagan franjas.
    foto = dibujar(azar) + azar.normal(0, 1.1, (H, W, 1)).astype("f4")
    if dibujar is luna:
        foto = foto[:, 216:2016]  # cuadrada, para que alrededor se vea el fondo
    Image.fromarray(np.clip(foto + 0.5, 0, 255).astype("u1")).save(carpeta / f"{dibujar.__name__}.jpg", quality=88, optimize=True)
