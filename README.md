<p align="center"><img src="arte/zas-icono.svg" width="96" alt="Zas"></p>

# Zas

Visor de imágenes para Windows con una sola obsesión: que la foto aparezca ya.

Abre, zoom, siguiente, cerrar. Sin edición, sin catálogo, sin nube.

**Estado: fase 1 (0.1.0).** Se puede usar a diario; falta validarlo en más equipos con Windows.

## Uso

Arrastrá una imagen sobre `zas.exe`, o abrilo solo y elegí una. Lee JPEG, PNG, WebP, GIF (primer cuadro) y BMP.

| Para | Teclado | Ratón |
|---|---|---|
| Siguiente / anterior | `→` `←`, Espacio / Retroceso, AvPág / RePág | Botones laterales |
| Primera / última | Inicio / Fin | |
| Zoom | `+` `-` | Rueda, hacia donde está el cursor |
| Tamaño real / ajustar | `1` / `0` | Doble clic alterna |
| Moverse con zoom | | Arrastrar |
| Pantalla completa / ventana | `F` o F11 | |
| Abrir otra | Ctrl+O | Soltarla sobre la ventana |
| Cerrar | Esc | |

## Por qué es rápido

- Decodifica cada JPEG directamente al tamaño de la pantalla, mientras se crea la ventana.
- El primer cuadro sale con GDI. La GPU se prepara después, ya con la foto a la vista.
- Las fotos vecinas se adelantan en segundo plano, con la actual siempre primero.
- La escala real se carga recién al hacer zoom.

## Partes

| Carpeta | Qué es |
|---|---|
| `crates/nucleo` | Decodificar, ajustar, galería y zoom. No depende del sistema operativo: servirá también en Mac. |
| `crates/zas` | El visor para Windows: Win32, GDI y Direct2D. |
| `crates/medidor` | Abre cada visor y mide, mirando la pantalla, cuánto tarda en aparecer la foto. |
| `arte` | Logo, icono y animación. |

## Compilar

Desde Linux, con Docker:

```bash
tools/compilar.sh --pruebas   # pruebas, clippy, formato y .exe en dist/
tools/probar-wine.sh          # usa el visor en Wine y deja capturas en .cache/humo
```

Los tiempos de Wine no representan a Windows. Para comparar en serio, ver [docs/fase-0.md](docs/fase-0.md).
