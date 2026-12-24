# Zas

Visor de imágenes para Windows con una sola obsesión: que la foto aparezca ya.

Abre, zoom, siguiente, cerrar. Sin edición, sin catálogo, sin nube.

**Estado: fase 0.** Un prototipo que abre un JPEG a pantalla completa y un medidor que lo compara con otros visores.

## Partes

| Carpeta | Qué es |
|---|---|
| `crates/nucleo` | Decodificar y reducir. No depende del sistema operativo: servirá también en Mac. |
| `crates/zas` | El visor para Windows. Dos pintores a comparar: GDI y Direct3D 11. |
| `crates/medidor` | Abre cada visor y mide, mirando la pantalla, cuánto tarda en aparecer la foto. |

## Compilar

Desde Linux, con Docker:

```bash
tools/compilar.sh --pruebas   # pruebas, clippy, formato y .exe en dist/
tools/probar-wine.sh          # prueba de humo; sus tiempos no representan a Windows
```

## Medir

En Windows, con `zas.exe` y `medidor.exe` en la misma carpeta, abrir `medidor.exe`. Detalle en [docs/fase-0.md](docs/fase-0.md).
