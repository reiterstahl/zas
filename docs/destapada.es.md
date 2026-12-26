# De la ventana destapada al cuadro de Windows

**Decisión para la 1.3.0.** Mantener el destapado actual. Forzar `GdiFlush` antes de destapar no adelantó la foto. Al medir con Desktop Duplication, la lectura del cuadro termina después de la marca que se publica. Acelerar esa lectura podría evitar perder cuadros, pero su duración no se puede descontar del resultado.

## Qué representan los 11 ms del Ryzen

En el monitor de 240 Hz, 37 ms hasta `destapada` y 48 ms hasta detectar la foto dejan una diferencia aparente de 11 ms, unos 2,6 refrescos. Hay dos relojes de partida. El visor cuenta desde la creación del proceso y el medidor desde antes de llamar a `CreateProcessW`. Además, las etapas y las mediciones ordinarias proceden de aperturas distintas. Para conocer el reparto en ese monitor hacen falta marcas de la misma apertura.

[DXGI](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/ns-dxgi1_2-dxgi_outdupl_frame_info) entrega `LastPresentTime` en el reloj de `QueryPerformanceCounter`. Es la actualización del escritorio que contenía la foto. La hora física del barrido de la pantalla queda fuera de esta medición.

1. Tomar `origen` antes de crear el proceso, `q_destapada` al volver de quitar `DWMWA_CLOAK` y `q_frente` al volver de `SetForegroundWindow`.
2. Traducir todas las marcas del mismo arranque a ms con `1000 × (t − origen) / frecuencia`. A ambos lados se usa el mismo contador de Windows.
3. Restar `destapada` a la hora del primer cuadro que alcanza 25 puntos. El tramo incluye la espera de la actualización del escritorio, el trabajo de la ventana que la condicione y la fase del refresco. No permite asignar tiempo exclusivo de CPU al compositor.
4. Restar esa hora a `listo`, tomado después de copiar y contar. Este costo posterior aporta **0 ms directos** al tiempo oficial con `LastPresentTime` válido. Si `AccumulatedFrames` es mayor que uno, la captura puede haber omitido una actualización previa. Con el capturador de respaldo por GDI la hora se toma después de copiar y la separación anterior no vale.

## Antes y después

[Ensayo de 64 pares](https://github.com/reiterstahl/zas/actions/runs/52001851430/job/160785259927) en Windows virtual, 1024 × 768 a 64 Hz, 4 hilos, JPEG de 24 MP en caché, `--pintor gdi`. Base `86f10f7` instrumentada y la misma con una llamada a `GdiFlush` entre `ValidateRect` y quitar el tapado. Orden alternado. En los [datos emparejados](resultados/2026-12-26-lab-destapada.csv), el par 0 es de calentamiento. Diferencias calculadas dentro de cada apertura. Medianas en ms.

| Tramo | Base | Con GdiFlush |
|---|---:|---:|
| Pedido → creación del proceso | 0,48 | 0,49 |
| Pedido → destapada | 69,43 | 69,10 |
| Destapada → regreso de SetForegroundWindow | 10,13 | 9,86 |
| Destapada → actualización con foto | 17,85 | 21,62 |
| Actualización → recuento terminado | 15,75 | 15,67 |
| Pedido → foto según el medidor | 91,37 | 92,90 |
| P95 de pedido → foto | 97,87 | 97,66 |

La mediana del cambio emparejado en la última marca visible fue de +0,23 ms. La variante ganó 31/64 pares. El intervalo aproximado del 99 % por rangos abarca de −14,04 a +14,19 ms, con saltos de un refresco. Las medianas de etapas no se suman.

En tres aperturas de la base se acumularon dos cuadros. En otra, el par 20, se mostró primero la ventana de espera. Al excluir esos cuatro pares, destapada → foto da 19,65 frente a 20,22 ms. En 22 de las 60 aperturas restantes de la base, el escritorio se actualizó **antes** de que volviera `SetForegroundWindow`. Quitar la activación no recuperaría necesariamente su duración y pondría en riesgo el foco y la barra de tareas.

## ¿Influye el observador?

En [otra sesión](https://github.com/reiterstahl/zas/actions/runs/52002821555/job/160786832583) se alternaron cuatro bloques de 17 aperturas con captura y cuatro sin ella. Se descartó la primera de cada bloque. La mediana de destapada → retorno de `DwmFlush` dio 24,93 ms sin captura y 25,22 con captura. El [control](resultados/2026-12-26-lab-captura.csv) compara marcas internas, desde la creación del proceso, y usa lanzadores distintos. Sirve para detectar perturbaciones grandes. Sin capturar no se sabe qué cuadro contenía la foto.

## Cómo repetirlo

La [instrumentación temporal](https://github.com/reiterstahl/zas/commit/9f9135c19eb1cdd74322dd063720dbadfeddbe46) conserva la hora de presentación de DXGI, escribe las marcas crudas del visor y espera a que termine antes de leer el registro. El visor espera 110 ms **después** de anotar `compuesto` para que el medidor alcance a ver la imagen. El [flujo del ensayo](https://github.com/reiterstahl/zas/blob/9f9135c19eb1cdd74322dd063720dbadfeddbe46/.github/workflows/trazas.yml) incluye la compilación. Los argumentos de laboratorio pertenecen exclusivamente a esos binarios.

Usar una carpeta de pruebas vacía con los dos ejecutables del artefacto `trazas`. El medidor de laboratorio usa y elimina `qpc.txt` en esa carpeta. Cerrar Zas y dejar el escritorio libre. Desde PowerShell, ejecutar

```powershell
.\medidor.exe --solo Ninguno --visor "base=$PWD\zas.exe|--base --pintor gdi --tiempos qpc.txt" --visor "flush=$PWD\zas.exe|--flush --pintor gdi --tiempos qpc.txt" --corridas 65 | Tee-Object -FilePath registros.txt
```

Comprobar que el método sea Desktop Duplication, conservar `real=1` y contar por separado las filas con `acumulados>1` o sin `q_foto`. Repetir a 60 y 240 Hz en el mismo monitor con idéntica resolución y escala. Estos resultados virtuales no se pueden trasladar al Ryzen por una regla de tres.
