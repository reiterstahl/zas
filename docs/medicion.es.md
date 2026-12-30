[English](measuring.md) · **Español**

# Cómo se mide

Decir «el más rápido» sin números no vale. Por eso Zas trae su propio medidor, que trata igual a todos los visores.

## Método

`medidor.exe` abre cada visor con una foto de prueba y vigila la pantalla con Desktop Duplication. El tiempo termina en el cuadro donde aparece el bloque magenta de la foto. No usa datos que informe el visor.

- La precisión es de un cuadro: 16,7 ms a 60 Hz.
- El orden de los visores rota en cada corrida.
- La primera corrida va aparte, porque puede incluir la carga del programa desde el disco.
- La foto se lee antes, así que todos la encuentran en la caché de Windows.
- Entre corridas cierra el proceso que abrió. Si un visor ya estaba abierto, lo omite.
- Zas se mide a pantalla completa y en tres modos, sin mirar tus preferencias: con sus opciones de fábrica (`Zas`), con fondo traslúcido (`Zas (traslúcido)`) y con el efecto de apertura (`Zas (con efecto)`).

Las fotos se generan en el momento y siempre son iguales: 24 MP por defecto; con `--completo`, también 12 y 45 MP, y la de 12 como la guarda un celular en vertical: acostada, con el aviso de que hay que girarla. Con `--foto archivo` se miden otras, por ejemplo las mismas en PNG o WebP. Tienen que conservar el bloque magenta del centro.

Con 20 corridas o más, la tabla suma el percentil 95 (P95): 19 de cada 20 aperturas tardaron eso o menos.

`--detalle` abre cada visor tres veces más por foto y mide otras dos cosas:

- **Imagen definitiva:** cuándo la foto deja de cambiar en la pantalla. Si un visor empieza con una versión borrosa, es el momento en que llega la nítida.
- **Memoria máxima:** lo más que llegaron a pedir de memoria propia el visor y los procesos que haya abierto.

## Uso

Con `zas.exe` y `medidor.exe` en la misma carpeta, cerrá los visores abiertos, ejecutá `medidor.exe` y no toques nada hasta que termine.

```
medidor.exe [--corridas 11] [--completo] [--detalle] [--foto archivo] [--solo Nombre] [--visor "Nombre=C:\ruta\visor.exe"]
```

Reconoce solo, si están en su carpeta habitual: IrfanView, JPEGView, ImageGlass, FastStone, XnView MP, Honeyview, nomacs, qView, QuickView y Fotos de Windows. Con `--solo` se miden solo los visores cuyo nombre contenga ese texto. Los portables se agregan con `--visor`. Con `"Nombre=C:\ruta\visor.exe|@Clase"` se abre como con un doble clic, con el programa que registró esa clase.

Los resultados quedan en `resultados/`:

- `resumen.md`: la tabla comparativa.
- `medidas.csv`: cada medición.
- `detalles.csv`: con `--detalle`, las tres aperturas extra de cada visor.
- `etapas-*.txt`: el desglose interno de Zas. Las marcas van en ms desde que Windows crea el proceso; con `dura_`, lo que tomó cada etapa.

Para investigar un cambio de rendimiento, consultá el [plan de experimentos](plan-rendimiento.es.md). Incluye una [comparación de dos ejecutables](plan-rendimiento.es.md#cómo-comparar-dos-versiones) y controles de calidad de imagen.

## Limitaciones

- Zas abre a pantalla completa y otros en ventana: Zas pinta más píxeles.
- Un visor que muestre primero una versión borrosa cuenta desde esa versión.
- Fotos de Windows se abre igual que desde el Explorador, y siempre de cero. En el uso diario puede estar ya en memoria.
- Con el efecto de apertura, el tiempo termina cuando la foto ya es lo bastante grande para reconocerla, mientras todavía crece.
