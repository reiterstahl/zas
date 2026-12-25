"""Dice si una versión de Zas abre más lento que otra, a partir de las medidas del medidor.

Uso: velocidad.py medidas.csv --nueva nueva --contra anterior estable --control anterior control

Se comparan aperturas de la misma ronda, una al lado de la otra, para que el ruido de la máquina
les toque a las dos. El intervalo de la mediana sale de contar pares, sin suponer ninguna forma
para los tiempos. Falla solo si la nueva es más lenta con seguridad, y por más que el margen.
"""

import argparse
import csv
import math
import statistics
import sys
from collections import defaultdict

Z = 2.576  # 99 %


def comparar(antes, despues):
    """Mediana e intervalo del cambio, en %. Cada lista tiene la misma ronda en el mismo lugar."""
    x = sorted(100 * (d / a - 1) for a, d in zip(antes, despues))
    n = len(x)
    salto = Z * math.sqrt(n) / 2
    bajo = max(0, math.floor(n / 2 - salto) - 1)
    alto = min(n - 1, math.ceil(n / 2 + salto))
    return statistics.median(x), x[bajo], x[alto]


def p95(x):
    return sorted(x)[math.ceil(len(x) * 0.95) - 1]


def main():
    p = argparse.ArgumentParser()
    p.add_argument("csv")
    p.add_argument("--nueva", required=True)
    p.add_argument("--contra", nargs="+", required=True)
    p.add_argument("--control", nargs=2, metavar=("A", "B"))
    p.add_argument("--margen", type=float, default=2.0, help="%% que se deja pasar")
    p.add_argument("--titulo", default="Velocidad")
    p.add_argument("--salida", help="archivo donde dejarlo, en vez de mostrarlo")
    a = p.parse_args()
    sys.stdout = open(a.salida, "w", encoding="utf-8") if a.salida else sys.stdout

    ms = defaultdict(dict)
    fallos = defaultdict(int)
    with open(a.csv, encoding="utf-8-sig") as f:
        for r in csv.DictReader(f, delimiter=";"):
            if not r["ms"]:
                fallos[r["visor"]] += 1
            elif r["corrida"] != "1":  # la primera carga el programa del disco
                ms[r["visor"]][r["foto"], int(r["corrida"])] = float(r["ms"])
    fotos = sorted({f for v in ms.values() for f, _ in v})

    print(f"## {a.titulo}\n")
    print("| Comparación | Foto | Mediana antes → ahora (ms) | P95 antes → ahora (ms) | Cambio | Seguro entre | |")
    print("|---|---|---:|---:|---:|---:|---|")

    def tabla(antes, ahora, nombre):
        lentas = []
        for foto in fotos + ["todas"]:
            pares = [k for k in ms[antes] if k in ms[ahora] and foto in (k[0], "todas")]
            if len(pares) < 20:
                raise SystemExit(f"Faltan medidas: {antes}/{ahora}, {foto}: {len(pares)} pares")
            x, y = [ms[antes][k] for k in pares], [ms[ahora][k] for k in pares]
            medio, bajo, alto = comparar(x, y)
            lenta, rapida = bajo > a.margen, alto < -a.margen
            if lenta:
                lentas.append(foto)
            print(
                f"| {nombre} | {foto} | {statistics.median(x):.1f} → {statistics.median(y):.1f} "
                f"| {p95(x):.1f} → {p95(y):.1f} | {medio:+.1f} % | {bajo:+.1f} y {alto:+.1f} % "
                f"| {'🔴 más lenta' if lenta else '🟢 más rápida' if rapida else ''} |"
            )
        return lentas, rapida

    lentas = {c: tabla(c, a.nueva, f"{c} → {a.nueva}")[0] for c in a.contra}
    ruidosa = False
    if a.control:
        antes, despues = a.control
        mal, bien = tabla(antes, despues, "control: el mismo programa dos veces")
        ruidosa = bool(mal) or bien
    print()

    for v in [a.nueva, *a.contra]:
        if fallos[v]:
            print(f"- `{v}`: la foto no apareció {fallos[v]} veces.")
    if fallos[a.nueva] > max(fallos[c] for c in a.contra):
        print("\n**🔴 La versión nueva dejó fotos sin mostrar.**")
        return 1
    lentas = {c: f for c, f in lentas.items() if f}
    if not lentas:
        print(f"**🟢 No es más lenta** (se avisa desde un {a.margen:g} % seguro).")
        if ruidosa:
            print("\nLa máquina estaba ruidosa: el control también dio diferencias.")
        return 0
    detalle = "; ".join(f"contra {c}: {', '.join(f)}" for c, f in lentas.items())
    if ruidosa:
        print(f"**🟡 No se puede decidir.** Salió más lenta ({detalle}), pero el control también dio diferencias. Repetir.")
    else:
        print(f"**🔴 Más lenta** ({detalle}).")
    return 1


if __name__ == "__main__":
    sys.exit(main())
