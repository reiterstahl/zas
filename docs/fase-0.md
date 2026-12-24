# Fase 0: ¿es alcanzable?

Queremos saber tres cosas antes de construir el visor completo:

1. Cuánto tarda Zas desde que se pide abrir una foto hasta que se ve.
2. Cuánto tardan los demás, medidos igual.
3. Si conviene pintar el primer cuadro con GDI o con Direct3D 11.

## Cómo se mide

El medidor abre cada visor con una foto de prueba y vigila la pantalla con Desktop Duplication. El tiempo termina en el cuadro donde aparece el bloque magenta de la foto. No usa datos que informe el visor.

- La precisión es de un cuadro: 16,7 ms a 60 Hz.
- El orden de los visores rota en cada corrida.
- La primera corrida va aparte, porque puede incluir la carga del programa desde el disco.
- La foto se lee antes, así que todos la encuentran en la caché de Windows.
- Entre corridas cierra el proceso que abrió. Si un visor ya estaba abierto, lo omite.

Las fotos se generan en el momento y siempre son iguales: 24 MP por defecto; con `--completo`, también 12 y 45 MP.

### Limitaciones

- Zas abre a pantalla completa y otros en ventana: Zas pinta más píxeles.
- Un visor que muestre primero una versión borrosa cuenta desde esa versión.
- No mide la app Fotos de Windows, que no se abre como un programa común.
- Zas todavía no aplica perfiles de color.

## Opciones

```
medidor.exe [--corridas 11] [--completo] [--visor "Nombre=C:\ruta\visor.exe"]
```

Reconoce solo, si están en su carpeta habitual: IrfanView, JPEGView, ImageGlass, FastStone, XnView MP, Honeyview, nomacs, qView y QuickView. Los portables se agregan con `--visor`.

Los resultados quedan en `resultados/`: `resumen.md`, `medidas.csv` y `etapas-*.txt` (desglose interno de Zas: marcas en ms desde que Windows crea el proceso y, con `dura_`, lo que tomó cada etapa).
