# Arranque de Zas 1.3.0 en Windows

## Qué se cargó antes de inicio

En la [prueba de arranque](https://github.com/reiterstahl/zas/actions/runs/52001851430/job/160785259919) tomé una instantánea de los módulos con `K32EnumProcessModules` al entrar en el `main` de Rust, antes de `usar_sistema` y de la marca `inicio`. Consulté los nombres después de obtener la lista. Esta ejecución terminó sin abrir una ventana y se excluyó de los tiempos.

| Grupo | Módulos observados al entrar |
|---|---|
| Sistema y ejecución | ntdll.dll, kernel32.dll, kernelbase.dll, bcryptprimitives.dll, msvcrt.dll, ucrtbase.dll, msvcp_win.dll |
| Ventanas y dibujo | user32.dll, win32u.dll, gdi32.dll, gdi32full.dll, dwmapi.dll |
| COM y RPC | oleaut32.dll, combase.dll, rpcrt4.dll |
| Entrada | imm32.dll |

La instantánea identifica lo que estaba presente en esa VM. No mide el costo por DLL, el orden de carga ni qué módulos adicionales se cargan en las PC de referencia. Las importaciones directas del ejecutable de 1.3.0 se comprobaron con `objdump -p zas.exe`. Incluyen `api-ms-win-core-synch-l1-2-0.dll`, que no aparece como un módulo independiente. `imm32.dll` ya estaba en memoria aunque Zas no la importa directamente. Direct3D, Direct2D y DirectComposition no aparecieron en la instantánea.

## Desactivar el método de entrada

Se probó `ImmDisableIME(0)` al empezar el hilo de ventana. Se resolvió la función con el cargador existente restringido a System32. La llamada se hizo después de `inicio` y antes de crear la ventana, como especifica [Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/imm/nf-imm-immdisableime). La reserva de tiempo hasta `inicio` ya había transcurrido. Por eso una eventual mejora ocurre **después** de esa marca.

Mediciones sobre `86f10f7` instrumentado, JPEG de 24 MP en caché, Windows virtual, 1024 × 768 a 64 Hz, cuatro hilos. Se alternaron las variantes dentro de cada sesión. Cada fila corresponde a una máquina diferente. La referencia y la variante usan el mismo ejecutable. Se descarta un par de calentamiento. `inicio` y `ventana` se refieren a la creación del proceso. El umbral se cuenta desde antes de crear el proceso, igual que en el medidor. Tiempos en ms.

| Sesión | Pares | Inicio | Ventana | Ventana antes | Foto visible | P95 visible |
|---|---:|---:|---:|---:|---:|---:|
| [Preferencias de fábrica A](https://github.com/reiterstahl/zas/actions/runs/52001851430/job/160785259919) | 64 | 6,50 → 6,50 | 8,96 → 8,14 | 62/64 | 77,29 → 75,93 | 95,50 → 91,74 |
| [Preferencias de fábrica B](https://github.com/reiterstahl/zas/actions/runs/52002821555/job/160786833004) | 96 | 5,69 → 5,68 | 7,78 → 7,10 | 93/96 | 63,65 → 60,66 | 87,47 → 79,42 |
| [Efecto original](https://github.com/reiterstahl/zas/actions/runs/52002821555/job/160786832840) | 96 | 6,59 → 6,61 | 11,80 → 9,80 | 94/96 | 97,53 → 94,79 | 126,42 → 126,86 |

Las dos primeras series abrieron directamente el archivo sin `--pintor`. Los tiempos de creación de ventana mejoraron de manera repetida. En la segunda serie, la mediana de la llamada a `SetForegroundWindow` bajó de 5,36 a 1,21 ms. El escritorio puede actualizarse antes de que esa llamada termine.

Para la foto visible, la mediana de diferencias emparejadas dio −1,91 ms en A y −0,56 ms en B. Los intervalos aproximados del 99 % por rangos abarcaron de −4,62 a +1,31 y de −2,88 a +0,33 ms. Con el efecto original, la petición a DirectComposition terminó 5,36 ms antes por par y el umbral mejoró en 67/96 pares, con mediana −4,79 ms e intervalo de −8,72 a −1,68 ms. En esa ruta `ShowWindow` se ejecuta antes de pedir el efecto.

## Cómo reproducirlo

La [instrumentación temporal](https://github.com/reiterstahl/zas/commit/9f9135c19eb1cdd74322dd063720dbadfeddbe46) distingue el ejecutable base y el que llama a la API por el primer argumento. La selección se hace en ambas variantes antes de leer las preferencias. La marca `ime` comprueba el retorno verdadero de la llamada. La diferencia frente a la base hasta `antes_monitor` fue de unos 0,009 ms por par, incluida la resolución de la función.

Usar los dos binarios del artefacto `trazas` en una carpeta de pruebas aparte. Los argumentos del ensayo son exclusivos de esa compilación. Se necesita el escritorio libre. El medidor de laboratorio lee y elimina `qpc.txt` en su carpeta.

```powershell
Start-Process .\zas.exe -ArgumentList '--modulos' -Wait
Get-Content .\modulos.txt
.\medidor.exe --solo Ninguno --visor "base=$PWD\zas.exe|--base --tiempos qpc.txt" --visor "ime=$PWD\zas.exe|--ime --tiempos qpc.txt" --corridas 97 | Tee-Object -FilePath arranque.txt
```

Para probar el efecto original, agregar `--pintor efecto` antes de `--tiempos` en ambas variantes. Cada salida `TRAZA` combina la detección externa con las etapas de esa misma apertura. Las marcas crudas `q_*` se expresan en ticks del mismo contador que `origen`. Las mediciones se realizan en sesión interactiva y con el archivo en caché.

## ¿Se suman el ahorro del IME y el del efecto?

El efecto original activa la ventana antes de pedir la animación. Si se pide antes de activar, la espera de activación puede quedar detrás de la primera entrega a DirectComposition. Para distinguir ambos aportes se comparó en cada sesión **el mismo orden de presentación** con y sin `ImmDisableIME`. Se hicieron 64 pares calientes por máquina con el mismo JPEG y con el orden inicial invertido en la segunda máquina.

| Orden en ambas variantes | Sesión | Ventana (ms) | Umbral de 25 puntos (ms) | Cambio emparejado en el umbral, mediana e intervalo del 99 % | Pares más rápidos |
|---|---|---:|---:|---:|---:|
| [Pedir → mostrar y activar](https://github.com/reiterstahl/zas/actions/runs/52003316566) | A | 10,64 → 9,22 | 82,55 → 82,57 | −0,06 [−8,36 a +4,57] | 33/64 |
| Pedir → mostrar y activar | B | 13,61 → 12,30 | 126,75 → 126,84 | −0,30 [−5,36 a +3,35] | 35/64 |
| [Mostrar → pedir → activar](https://github.com/reiterstahl/zas/actions/runs/52004195188) | A | 9,97 → 8,50 | 88,31 → 80,99 | −1,89 [−9,60 a +2,35] | 38/64 |
| Mostrar → pedir → activar | B | 43,30 → 12,44 | 110,00 → 107,57 | −0,39 [−3,80 a +1,78] | 33/64 |

En la última sesión B se produjo un retraso llamativo entre `iconos` y `creada`. La mediana de ese tramo, que incluye registro de clase y creación de ventana, fue de 30,90 ms sin desactivar el IME y de 0,46 ms al desactivarlo. En 48/64 aperturas del control y 8/64 de la variante la ventana tardó más de 30 ms. Aun así, la foto llegó a la etapa de presentación a los 63,68 y 65,38 ms respectivamente. El ahorro quedó solapado con la preparación de la imagen. En la sesión A el P95 del umbral incluso pasó de 106,37 a 120,90 ms.


El primer orden fue una variante exploratoria. El segundo corresponde al orden elegido en [#9](https://github.com/reiterstahl/zas/pull/9) para pantalla completa. Se usaron las [marcas de laboratorio](https://github.com/reiterstahl/zas/commit/ca3c571ac73ee859532f0f35cd0dca9ac582155f) en ambos brazos de la prueba, con idéntica resolución y efecto. El intervalo se calcula sobre diferencias en ms con el método de rangos de `tools/velocidad.py`. Cada contraste está condicionado al equipo y la sesión.

[CSV de todas las sesiones](resultados/2026-12-26-lab-ime.csv). `par=0` es el calentamiento. Las filas se emparejan por sesión y par. `base`, `antes` y `activar` son los controles de cada orden. `ime` y `ambas` incluyen la llamada a `ImmDisableIME`. `inicio_ms` y `ventana_ms` cuentan desde la creación del proceso. `hasta_frente` es la duración de la activación después de destapar. `iconos`, `creada`, `destapada`, `foto`, `commit`, `primero` y `umbral` cuentan desde el lanzamiento externo. Una celda vacía indica que esa ruta no registró la marca. `acumulados` corresponde a DXGI en el cuadro del umbral.

## Decisión

Conservar el método de entrada. La ganancia interna de crear la ventana antes es repetible. Los tiempos de apertura con el efecto original no se pueden sumar al cambio de orden del compositor. Desactivar la entrada en el hilo de la ventana podría afectar, por ejemplo, la escritura en un diálogo de apertura de archivos. Ninguno de estos ensayos verificó escritura en japonés, chino o coreano. Para reabrir esta vía conviene medir con el orden definitivo y los métodos de entrada de las PC de referencia, incluyendo apertura sin imagen y el diálogo de archivos.
