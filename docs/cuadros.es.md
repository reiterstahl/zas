# Cuánto tarda en crecer la foto

El medidor espera que el bloque magenta cubra 25 de los 5184 puntos de su cuadrícula. Con efecto, el primer cuadro que trae algo de la foto puede llegar antes. La opción `--cuadros` registra los dos momentos dentro de la misma apertura. Mantiene el umbral habitual para comparar visores.

En la carpeta del medidor, con el escritorio libre y Zas cerrado, ejecutá en PowerShell

```powershell
.\medidor.exe --solo Ninguno --visor "opaco=$PWD\zas.exe|--pintor gdi" --visor "efecto=$PWD\zas.exe|--pintor efecto" --cuadros --corridas 41
```

El medidor prepara el JPEG de 24 MP, sitúa el cursor en (40, 40) y alterna el orden. Anotá la escala de Windows y conservá el método, la resolución y los Hz de `resultados/resumen.md`. Descartá la primera apertura de cada visor al calcular las medianas.

## Cómo leer resultados/cuadros.csv

Cada fila corresponde a una apertura lograda, identificada por foto, visor y corrida como en `medidas.csv`. Consultá también ese archivo para detectar aperturas fallidas.

- `primero_ms` y `puntos_primero` indican el primer cuadro observado con al menos un punto magenta y cuántos puntos cubre. Un punto aislado puede provenir de otra ventana.
- `umbral_ms` y `puntos_umbral` indican el primer cuadro que cumple el criterio oficial. La hora coincide con `medidas.csv` salvo el redondeo. Restá `primero_ms` a `umbral_ms` en cada fila. Si da cero, la cuadrícula ya alcanzó el umbral en el primer cuadro observado. Puede haber cuadros anteriores sin coincidencias.
- `listo_ms` se toma al terminar de analizar el cuadro del umbral. Con Desktop Duplication, `umbral_ms` usa la hora de presentación comunicada por Windows. La diferencia incluye entrega, copia y recuento. No se suma al tiempo publicado.
- `acumulados_primero` y `acumulados_umbral` son los valores de `AccumulatedFrames`. Más de uno avisa que el medidor pudo saltarse cuadros. Un campo vacío indica que falta una hora de presentación de Windows, por ejemplo con la captura de respaldo GDI. En ese caso la hora incluye la copia y no se puede aislar el costo de captura con esta resta.
- `qpc_inicio` y `qpc_hz` permiten alinear las marcas del mismo arranque con otro registro de `QueryPerformanceCounter`. Un instante `t` de ese reloj está a `1000 × (t − qpc_inicio) / qpc_hz` ms del pedido.

La cuadrícula mide la aparición de una zona con color conocido. Para interpretar el resultado, separá el primer punto observado, el cruce del umbral y el final de la animación. La última marca interna `compuesto` incluye el relevo al cuadro definitivo.
