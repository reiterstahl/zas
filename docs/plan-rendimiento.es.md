# Cómo investigar el próximo milisegundo de Zas

La pregunta para cada cambio es **cuánto tarda en verse la foto correcta**. Si una etapa termina antes, hay que seguir el ahorro hasta la pantalla. También importan las aperturas lentas, la memoria, el momento en que la foto queda nítida y la respuesta al primer gesto.

Esta guía parte de [1.1.0 en db70981](https://github.com/reiterstahl/zas/tree/db70981cc1337df05a8393414d0757cd8cbb5aff), con los cuatro primeros PR integrados. Las propuestas de este documento están pendientes de evaluación. Los resultados medidos identifican la versión y el método. Las cifras históricas sirven para elegir un ensayo. La decisión de integrar se toma sobre la rama vigente.

## Por dónde empezar

| Si querés mejorar… | Primer experimento | Señal para seguir |
|---|---|---|
| El efecto en la laptop | [Separar las esperas del compositor](#1-esperas-del-compositor) y repetir [#4](https://github.com/reiterstahl/zas/pull/4) en la pantalla de 60 Hz | Se adelanta la primera foto visible sin empeorar el P95 |
| La apertura opaca de todos los días | [Medir la espera de la primera franja y el costo de GDI](#2-primera-franja-y-pintura-por-gdi) | La ventana o la última entrega retienen una foto que ya podría mostrarse |
| El arranque de todas las rutas | [Separar creación del proceso, opciones, DLL e iconos](#3-arranque-y-apertura-del-archivo) | Una tarea previa a la ventana retrasa el trabajo que termina último |
| Las fotos grandes | [Localizar la última franja](#4-reparto-del-jpeg-entre-núcleos) y [contar copias](#5-copias-y-memoria) | Hay núcleos ociosos esperando a uno, o transferencias evitables antes de presentar |
| Fotos fuera de caché | [Separar lectura y decodificación](#6-lectura-en-paralelo-con-la-decodificación) | La espera del almacenamiento pesa sobre el tiempo total |
| El ajuste al tamaño de pantalla | [Separar reducción, bordes y color](#7-escalado-simd-y-elección-de-tamaño) | Un bucle concreto concentra el tiempo y admite otra implementación exacta |
| El resto de la experiencia | [Otros formatos](#8-otros-formatos-y-color) y [navegación](#9-navegación-y-zoom) | Un gesto queda detrás de trabajo que ya perdió prioridad |

Otros experimentos de [compilación, selección de algoritmos y hardware](#10-compilación-especialización-y-hardware) requieren primero identificar qué limita la apertura.

El **compositor** y el **reparto del JPEG** se pueden investigar en paralelo porque tocan módulos distintos. Para evitar trabajo duplicado, conviene anotar en el PR de coordinación qué mide cada persona, el commit y los archivos que piensa tocar. Compará cada cambio por separado antes de probar la combinación.

[Datos de partida](#datos-de-partida) · [Experimentos](#experimentos) · [Cómo comparar](#cómo-comparar-dos-versiones) · [Plantilla para el próximo PR](#plantilla-para-el-próximo-pr)

## Datos de partida

### Dónde se pierde tiempo en las dos máquinas de referencia

Cada celda muestra la **mediana / P95 en ms** de Zas 1.0.0, con el JPEG en caché. Se separó la primera apertura y quedaron 20 por celda. El P95 indica cuánto tardó en completarse el 95 % de las aperturas. Con 20 mediciones corresponde al valor 19 al ordenarlas de menor a mayor. Sirve para identificar casos que interesa repetir con más muestras.

| Equipo y foto | Opaca | Traslúcida | Con efecto |
|---|---:|---:|---:|
| Ryzen 9 9900X, 240 Hz, 12 MP | 53,8 / 56,6 | 87,2 / 97,8 | 100,5 / 114,7 |
| Ryzen, 24 MP | 63,9 / 66,3 | 83,3 / 94,9 | 101,2 / 115,1 |
| Ryzen, 45 MP | 63,2 / 66,5 | 84,2 / 95,3 | 101,5 / 111,6 |
| Core i7-10875H, 60 Hz, 12 MP | 118,0 / 148,1 | 122,7 / 148,9 | 223,2 / 254,5 |
| Core i7, 24 MP | 147,1 / 175,0 | 150,7 / 180,1 | 211,9 / 268,3 |
| Core i7, 45 MP | 151,2 / 174,7 | 154,5 / 182,4 | 226,5 / 273,5 |

Calculado a partir de los CSV del [escritorio](resultados/2026-12-25-zas-1.0.0-ryzen-9900x.csv) y la [laptop](resultados/2026-12-25-zas-1.0.0-i7-10875h.csv). El [README](../README.es.md#resultados) describe las configuraciones y los resultados de otros visores.

En la laptop, para 12 MP, hay unos 105 ms entre las medianas opaca y con efecto. El [medidor](../crates/medidor/src/pantalla.rs) busca magenta en una cuadrícula de 96×54 puntos y exige al menos 25 coincidencias. Parte de la diferencia puede ser el tiempo que tarda la imagen en crecer hasta cubrir suficientes puntos. Para separar diseño visual y costo de implementación, mantené iguales el punto de partida, la duración y la curva. El escritorio también cambia de CPU, GPU, resolución y software instalado. Para aislar los Hz, cambiá la frecuencia en **un mismo equipo**.

### Qué ya está hecho

- El pedido de la foto comienza antes de crear la ventana. La GPU provisional también se pide temprano cuando hace falta el compositor. Ver [ventana.rs](../crates/zas/src/ventana.rs).
- El JPEG paralelo ya reduce cada franja, aprovecha SSE2 para el ancho y entrega filas terminadas. La ruta opaca las pinta por GDI con la ventana tapada y la destapa al completar la foto. [f07c0fa](https://github.com/reiterstahl/zas/commit/f07c0fa8107ce6fc78717b54febdd66789a8b28e) pospone la activación para evitar que se superponga la barra de tareas.
- [#1](https://github.com/reiterstahl/zas/pull/1) copia a escala 1:1 en `estirar`. [#2](https://github.com/reiterstahl/zas/pull/2) guarda iconos pequeños como DIB. [#3](https://github.com/reiterstahl/zas/pull/3) aprovecha el primer cuadro compuesto válido y evita volver a presentarlo cuando se puede.
- [#4](https://github.com/reiterstahl/zas/pull/4) ya inicia la animación y prepara el cuadro definitivo durante el vuelo. La marca `inicio_efecto` se toma justo antes de pedir esa confirmación.

### Dos resultados que conviene conservar

**Inicio adelantado del efecto.** [Ensayo con el medidor](https://github.com/reiterstahl/zas/actions/runs/51826688490) en un escritorio virtual de 1024×768 a 64 Hz con Desktop Duplication. Se comparó `8f4c524` con `26788f2`, antes del cambio de la barra de tareas. [CSV de las 240 aperturas](resultados/2026-12-25-efecto-8f4c524-26788f2.csv). En el CSV, `base` corresponde a `8f4c524` y `cambio` a `26788f2`. Cada JPEG tuvo 40 rondas alternadas, con la primera aparte.

| JPEG | Mediana base → cambio (ms) | P95 base → cambio (ms) | Pares favorables |
|---|---:|---:|---:|
| 12 MP | 100,1 → 93,5 | 118,3 → 127,4 | 28/39 |
| 24 MP | 116,5 → 110,2 | 140,0 → 133,7 | 25/39 |
| 45 MP | 136,4 → 135,2 | 152,8 → 156,5 | 20/39 |

En [otra sesión](https://github.com/reiterstahl/zas/actions/runs/51826260335/job/160225740643), una sonda que miraba solo el centro dio 120 ms en ambas versiones para 24 MP, en 60 pares. Las capturas finales del área de la foto coincidieron con 1.0.0 para los tres JPEG. Vale la pena repetir el P95 en 12 y 45 MP. El resultado de 45 MP por sí solo da poco motivo para esperar una mejora.

**Subida por franjas.** El [primer ensayo](https://github.com/reiterstahl/zas/actions/runs/51824547793) comparó la carga entera, el envío directo y las órdenes diferidas. Con efecto en una ventana grande, el envío directo adelantó la preparación de la superficie de 114,25 a 104,10 ms, pero el pedido de la animación pasó de 157,60 a 157,50 ms. Con fondo traslúcido y sin efecto, la mediana hasta `compuesto` pasó de 225,40 a 238,80 ms en esa configuración.

El [ensayo posterior con los tres primeros PR integrados](https://github.com/reiterstahl/zas/actions/runs/51826314935) separó las contribuciones. Son 48 rondas por tamaño, con la misma foto de 24 MP y tres variantes del mismo ejecutable instrumentado. La tabla mide hasta el retorno de `WaitForCommitCompletion`.

| Ventana | Base | Efecto adelantado | Efecto adelantado + franjas | Pares favorables al añadir franjas |
|---|---:|---:|---:|---:|
| Normal | 111,25 ms | 109,90 ms | 109,10 ms | 23/48 |
| Forzada a 3840×2160 | 135,50 ms | 121,85 ms | 120,25 ms | 29/48 |

La ventana grande simuló más píxeles en un escritorio virtual. Se usó WARP, el dispositivo provisional por software. Una confirmación interna puede preceder al primer cuadro visible. Reabriría el experimento de franjas si una traza en hardware de referencia muestra que la carga completa sigue retrasando ese primer cuadro. Conservaría como control la carga entera y comprobaría filas faltantes, repetidas, entregadas fuera de orden y pedidos cancelados.

### Cómo se solapan el trabajo y las esperas

| Momento | Cargador | Hilo de ventana y presentación |
|---|---|---|
| Se conoce la ruta | Lee el archivo, interpreta la cabecera y prepara la decodificación | Pide el dispositivo provisional si corresponde y crea la ventana |
| Primera foto opaca | Recibe de los trabajadores las filas completas y las entrega a GDI | La ventana se muestra tapada. El cargador puede pintar por GDI hasta que la ventana recupere el control |
| Primera foto traslúcida | Termina el mapa de CPU | Recibe el dispositivo, sube la foto y presenta el cuadro compuesto cuando están listos ambos recursos |
| Primera foto con efecto | El mapa completo ya está disponible para animarlo | Prepara la superficie del efecto, inicia el vuelo, pinta debajo y hace el relevo |
| Después del primer cuadro | Puede empezar a adelantar vecinas | Solicita la gráfica definitiva si hace falta y prepara las demás funciones |

El orden relativo entre hilos cambia en cada apertura. Los temporizadores de [app.rs](../crates/zas/src/app.rs) permiten mostrar un aviso de espera o recurrir a otra ruta. Clasificar esas aperturas por separado ayuda a entender el P95. Contarlas también en el total evita ocultar un costo que sí percibe la persona.

## Experimentos

Las siguientes fichas proponen cambios aislados. Conviene empezar con una medición que pueda descartar la hipótesis. Los números de una ficha identifican variantes de prueba, sin prometer cuántos milisegundos darán.

### 1. Esperas del compositor

**Primer paso tras [#4](https://github.com/reiterstahl/zas/pull/4).** Repetir en las dos máquinas la comparación del efecto con los cambios de la barra de tareas presentes en ambos ejecutables. Se puede comparar `f07c0fa` con `db70981`. Así se aísla la contribución del efecto.

**Dónde mirar.** [app.rs](../crates/zas/src/app.rs) decide cuándo mostrar la ventana y cuándo pedir otro dispositivo. [gpu.rs](../crates/zas/src/gpu.rs) hace `CreateBitmap`, `EndDraw` y `Present(1)`. [compositor.rs](../crates/zas/src/compositor.rs) prepara la superficie, confirma los cambios y cambia el visual que cubre el dibujo. [ventana.rs](../crates/zas/src/ventana.rs) implementa `esperar_composicion` con `DwmFlush`.

1. Medir por separado la creación de dispositivos en `encargar_gpu`, la entrega de `Mensaje::Gpu` y el trabajo de `Gpu::nueva` en el hilo de ventana. Diferenciar WARP y el dispositivo definitivo. Una marca `gpu` tardía puede incluir tiempo en la cola de mensajes.
2. Medir antes y después de subir el mapa, preparar la superficie, dibujar, presentar, llamar a `Commit` y esperar la confirmación. Contar las veces que aparece cada operación y anotar si la ventana estaba oculta.
3. Separar el primer cuadro visible del relevo al terminar la animación. `poner_debajo` espera dos composiciones para que la foto no desaparezca durante el relevo. Si una espera ocurre después de ver la foto, investigar su efecto sobre la respuesta al primer gesto y la estabilidad del cuadro final.
4. Comparar el mismo monitor a dos frecuencias compatibles, con resolución y escala fijas. El intervalo entre refrescos es `1000 / Hz` ms. A 60 Hz son 16,67 ms y a 240 Hz, 4,17 ms. Buscar desplazamientos de un intervalo en la distribución de aperturas. Conservar también la duración de CPU para distinguir un cambio de trabajo de uno de sincronización.
5. Si domina la preparación del dispositivo, probar diferir un recurso que el primer dibujo nunca usa. Si domina una espera, cambiar una sola dependencia y comprobar qué cuadro cubría antes. Si solo mejora la marca interna, descartar el cambio como aceleración del primer cuadro.

**Casos delicados.** Foto grande y efecto de 20 ms, transparencia con y sin efecto, dispositivo lento, ventana tapada, cambio de tamaño, pérdida de GPU, cambio de WARP a hardware y primer clic tras la apertura. Revisar también el fondo antes y después del relevo. Un fotograma negro, una desaparición o un cambio de color invalidan la variante.

### 2. Primera franja y pintura por GDI

**Hipótesis.** El hilo que entrega las filas puede esperar a que exista la ventana o gastar demasiado tiempo pintando entregas muy pequeñas, incluso después de terminar el trabajo paralelo.

- [adelanto.rs](../crates/zas/src/adelanto.rs) espera en `HAY_LUGAR` mientras el destino está pendiente. Registrar cuándo llegó la primera parte, cuánto esperó, cuántas filas se pintaron antes de la última franja y si `terminar` pudo aprovecharlas.
- [gdi.rs](../crates/zas/src/gdi.rs) obtiene y libera el contexto en cada `pintar_filas`. [paralelo.rs](../crates/nucleo/src/paralelo.rs) entrega algunas filas de borde por separado al cerrar la reducción. Separar llamadas de una fila, franjas enteras, cantidad de bytes y tiempo acumulado.
- Si predominan los bordes, comparar la entrega actual con agrupar únicamente filas ya completas y contiguas en memoria. No esperar a la siguiente franja para formar un grupo. Si las filas casi nunca son contiguas, abandonar esa idea antes de añadir una copia.
- Si domina la espera de la ventana, distinguir cuánto de ella quedó cubierto por el trabajo de otros hilos. Probar una ruta de entrega alternativa solo si la espera retrasa la última fila. Respetar la vida de los datos prestados por `Parte`.

**Comprobar.** JPEG que llega antes que la ventana, franjas desordenadas, una sola fila pendiente, orientación EXIF, cambio de pedido al mismo tamaño, fallo de decodificación, aviso de espera y cambio de monitor. Verificar la foto completa al destapar, las barras y la posición de la barra de tareas. Si se pierde el adelanto, la pintura completa debe seguir funcionando.

### 3. Arranque y apertura del archivo

**Lectura de las marcas actuales.** En [ventana.rs](../crates/zas/src/ventana.rs), `inicio` se toma al entrar en `ejecutar`, `iconos` después de obtener ambos iconos, `creada` tras crear la ventana y `ventana` al volver de `crear`. El intervalo hasta `iconos` también incluye monitor, opciones y lanzamiento del cargador. Atribuir todo ese intervalo a los iconos sobreestimaría el ahorro.

| Tramo | Qué registrar | Variante si hay evidencia |
|---|---|---|
| Creación del proceso → `inicio` | Módulos cargados y primera ejecución frente a las siguientes | Revisar una dependencia importada que solo se use mucho después |
| `inicio` → primer pedido | Monitor, opciones, preferencias, hilo listo y apertura efectiva del archivo | Iniciar la apertura cuando la ruta sea inequívoca, conservando la comprobación del destino y el color |
| Pedido → `creada` | Inicio y fin de la lectura de cada icono, registro de clase, creación de la ventana | Diferir una tarea secundaria que aún preceda a la primera ventana |
| `creada` → primera entrega aprovechable | Recepción de mensajes, tamaño efectivo y `adelanto::empezar` | Eliminar una espera comprobada del cargador |

[dinamico.rs](../crates/zas/src/dinamico.rs) ya resuelve funciones de varias DLL a demanda. Comparar las importaciones del ejecutable con las cargas observadas al abrir en cada modo. Registrar qué módulos pertenecen a utilidades del equipo. Conservar la búsqueda restringida de DLL, las comprobaciones iniciales, la bienvenida, el DPI y los iconos correctos en la barra de tareas.

Medir también el doble clic habitual sin `--pintor`. Esa opción evita leer preferencias y puede ocultar parte del costo de la apertura cotidiana. Probar rutas con espacios, caracteres no ASCII, red, acceso denegado y apertura sin archivo. Si la lectura anticipada no mueve el primer byte leído o queda oculta por otro trabajo, descartarla.

### 4. Reparto del JPEG entre núcleos

**Primer candidato independiente de #4.** [foto.rs](../crates/nucleo/src/foto.rs) limita `nucleos` a 16. [paralelo.rs](../crates/nucleo/src/paralelo.rs) exige al menos dos hilos y 200 KiB para intentar repartir. Apunta a tres franjas por hilo, sujeto al número de filas y a los cortes válidos. Cada trabajador toma el siguiente trabajo de una cola. La suma de tiempos de los trabajadores puede superar el tiempo de reloj.

1. Registrar por foto el tamaño comprimido, dimensiones, submuestreo, factor de reducción, cantidad real de cortes, hilos, franjas y motivo de retorno a la ruta habitual. Separar JPEG con marcas de reinicio y sin ellas.
2. Medir `Cortes::por_marcas` o `Cortes::por_recorrido`, formación de franjas, decodificación, reducción, ICC y `Reductor::cerrar`. Registrar cuándo termina cada trabajador su primera y su última franja. Volcar los tiempos fuera del tramo medido para evitar que el registro serialice los hilos.
3. Fijar el límite de hilos y comparar dos, tres y cuatro franjas por hilo. Después fijar la mejor división y variar solo los hilos. Incluir fotos cercanas al umbral de 200 KiB, una muy comprimible y otra ruidosa de iguales dimensiones.
4. Si un trabajador termina mucho después que el resto, investigar la distribución del trabajo. Si domina el recorrido previo, optimizar primero ese recorrido. Si domina el costo de crear hilos en fotos pequeñas, estudiar el umbral de entrada.
5. En equipos híbridos, registrar dónde ejecuta Windows los hilos y qué pasa con la ventana durante la decodificación. Comparar primero contra el planificador sin restricciones. Considerar afinidad únicamente si se puede demostrar una diferencia repetible sin perjudicar equipos distintos.

**Decisión.** Conservar una política sencilla que se pueda elegir con datos ya disponibles. Rechazar una mejora que solo funcione con el ruido de las fotos sintéticas, altere un borde, impida cancelar o deje sin tiempo al hilo de la ventana.

### 5. Copias y memoria

Un búfer BGRX de 6000×4000 ocupa 96 000 000 bytes, unos 91,6 MiB. Esa cuenta sirve como escala. En el camino paralelo reducido, Zas ya puede evitar guardar ese búfer entero.

| Lugar | Qué contar | Qué probar solo si domina |
|---|---|---|
| `foto::leer` y `paralelo::sin_escapes` | Tamaño comprimido, bytes recorridos, capacidad y vida de cada vector | Evitar construir un intermedio cuando el algoritmo pueda consumir los mismos bytes |
| `Cortes::armar`, `propia` y `bgrx` | Bytes creados por franja, máximo simultáneo y reutilización por hilo | Reutilizar un temporal del trabajador, acotado a la apertura |
| [orientacion.rs](../crates/nucleo/src/orientacion.rs) | Copias de fotos que ya se redujeron y aún requieren giro | Escribir el último paso en el destino orientado, con idéntico orden de operaciones |
| `Gpu::subir` y `Compuesta::superficie` | Dimensiones, filas, tiempo de CPU y espera posterior de cada consumidor | Evitar una transferencia cuyo resultado pueda aprovecharse con el mismo formato y dispositivo |

Separar memoria reservada, bytes realmente escritos y pico del proceso. `propia` ya se reutiliza dentro del trabajador. Una reserva grande o un vector inicializado a cero no demuestran por sí solos un costo equivalente en escrituras físicas. Antes de cambiar la inicialización, comprobar que todos los caminos escriben cada fila, incluidos error, cancelación y bordes parciales. Mantener los límites y permisos de memoria del cargador.

### 6. Lectura en paralelo con la decodificación

En [foto.rs](../crates/nucleo/src/foto.rs), `preparar` espera a que `leer` termine `read_to_end` para llamar a `interpretar`. Ya hay solapamiento con la creación de la ventana. La oportunidad pendiente es adelantar trabajo **dentro de la carga**.

- Separar apertura, consulta de tamaño, primer bloque, lectura restante y tiempo hasta los primeros metadatos útiles. Ensayar caché caliente, primera lectura documentada, USB y red en series distintas. El medidor habitual precarga la foto.
- Empezar por la hipótesis más chica. Si hay espera suficiente, intentar identificar la cabecera mientras llegan los demás bytes. Medir cuántas veces hace falta recorrerlos dos veces y cuántos archivos carecen aún de los metadatos necesarios.
- La división del JPEG puede necesitar el flujo comprimido y sus cortes. Mantener la ruta completa cuando falten datos para decidir orientación, ICC, escala o límites. No confundir una lectura parcial con un JPEG truncado definitivo.
- Probar archivo que cambia de tamaño, error de lectura, cancelación al navegar y rutas lentas. Medir también la memoria retenida al cancelar. Si la ganancia solo existe en red, evaluar esa ruta de forma independiente.

### 7. Escalado, SIMD y elección de tamaño

En [jpeg.rs](../crates/nucleo/src/jpeg.rs) ya se elige un factor de decodificación que cubre el destino. Para la primera imagen se usan potencias de dos. La apertura a escala real admite octavos cuando hay que limitar el lado. [escalar.rs](../crates/nucleo/src/escalar.rs) calcula los pesos, reduce por franjas y resuelve filas compartidas. En el camino paralelo hay ajuste dentro de `dura_decodificar` aunque `dura_ajustar` sea casi cero.

**Orden de prueba sugerido.**

1. Separar el costo de preparar tablas, aplicar columnas, combinar filas, resolver bordes y aplicar el perfil. Usar anchos pares, impares y apenas por encima o debajo de una reducción exacta. Incluir casos horizontales y verticales.
2. Si domina un bucle concreto, comparar su ruta actual con una variante AVX2 elegida en ejecución solo donde se admita. Mantener la ruta anterior para el resto. Comparar byte por byte con la implementación de referencia, incluido el redondeo y las últimas columnas.
3. Si domina el intermedio, probar fusionar dos pasos conservando los mismos pesos, orden, precisión y límites. Un cambio de factor del decodificador puede cambiar los píxeles. Exigir equivalencia con 1.0.0 antes de considerarlo como optimización.

El ensayo local mide el bucle. La decisión se toma al abrir imágenes completas. Aprovechar `los_atajos_y_las_franjas_dan_exactamente_lo_mismo` y `las_partes_adelantadas_arman_la_foto_terminada`. Verificar también EXIF 1 a 8, ICC, escala 1:1, reducción extrema y anchos que dejan una cola menor que el vector.

### 8. Otros formatos y color

| Ruta | Qué aislar | Control visual y funcional |
|---|---|---|
| PNG y WebP estáticos en [foto.rs](../crates/nucleo/src/foto.rs) | Decodificación, conversión a RGBA, reordenamiento en `a_mapa`, opacidad y fondo | Paleta, alfa parcial, foto opaca, fondo de color y perfil incrustado |
| HEIC y AVIF en [sistema.rs](../crates/zas/src/sistema.rs) | Inicio del decodificador de Windows, copia de píxeles y detección de opacidad | Orientación, color, códec disponible y aviso si falta |
| GIF, APNG y WebP animado en [animacion.rs](../crates/nucleo/src/animacion.rs) | Tiempo al primer cuadro, preparación del segundo y costo de sostener el ritmo | Orden, duración, bucle, pausa, navegación durante la reproducción y consumo de memoria |
| Perfiles en [color.rs](../crates/nucleo/src/color.rs) | Lectura del perfil, construcción de la conversión y aplicación por fila | RGB, CMYK, transparencias y color del fondo sin alterar |

Empezaría por dos PNG de las mismas dimensiones, uno opaco y otro con alfa. Comprobar si la conversión recorre los mismos bytes más veces de las necesarias. Si es así, probar combinar solo dos recorridos. Conservar el orden de conversión de color y composición del fondo. Para animaciones, cualquier mejora del primer cuadro debe mantener el ritmo de los siguientes.

### 9. Navegación y zoom

Después de la primera foto, [cargador.rs](../crates/nucleo/src/cargador.rs) puede sumar entre uno y tres hilos para las vecinas. El presupuesto de 512 MiB gobierna las reservas del cargador. No representa un techo para todo el proceso. Una vecina puede convertirse en la imagen urgente mientras espera.

**Ensayo.** Usar una galería fija de tamaños mezclados. Repetir avance pausado, ráfaga de diez avances, inversión inmediata de dirección, salto a una foto grande y zoom 1:1 antes de que termine la precarga. Repetir con poca memoria y con archivos en red.

**Registrar por gesto.** Instante de la tecla o la rueda, imagen solicitada, acierto de precarga, trabajo descartado, primer cuadro correcto, llegada del detalle completo, pico de memoria y momento de liberación. Contar cuántas imágenes intermedias se muestran después de cambiar de intención.

**Variantes independientes.** Adelantar la siguiente foto según el sentido de navegación, cancelar antes el trabajo obsoleto o reservar más capacidad para el pedido actual. Comparar cada variante con el comportamiento existente. Si aumentar los aciertos de precarga empeora el zoom o el P95 de cambio de sentido, revisar el reparto antes de ampliar la caché.

### 10. Compilación, especialización y hardware

| Idea | Prueba mínima | Cuándo dejarla de lado |
|---|---|---|
| Optimización guiada por perfiles (PGO) | Mantener [el perfil de release](../Cargo.toml) con optimización 3, LTO completo y una unidad de generación. Entrenar con aperturas y navegación variadas. Evaluar en archivos distintos a los de entrenamiento | Mejora solo las muestras de entrenamiento, dificulta reproducir el binario o perjudica otros formatos |
| Disposición del código en el ejecutable | Medir qué partes se ejecutan antes de la primera foto y cuánto tarda la primera ejecución frente a las siguientes | El trabajo dominante está en imágenes, controlador o esperas y el cambio solo reduce el tamaño del archivo |
| Reutilización de memoria o asignador especializado | Contar reservas, volumen y duración. Comparar primero reutilización limitada por trabajador con la base | Aumenta la memoria retenida, empeora el arranque o complica la cancelación sin ganar tiempo visible |
| Selección de algoritmo según la foto y el equipo | Probar una regla sencilla basada en dimensiones, bytes comprimidos, destino o hilos disponibles. Validarla en máquinas fuera del ajuste | El costo de decidir consume el ahorro o la regla está ajustada a una sola CPU |
| JPEG por hardware | Verificar disponibilidad por equipo y archivo. Medir creación del dispositivo, decodificación, transferencias, color y presentación desde proceso nuevo | Difiere un píxel, tarda más en arrancar, requiere pasos extra para zoom o carece de retorno fiable al camino actual |

Dejaría el JPEG por hardware para el final. Para una sola apertura hay que recuperar el costo inicial con una sola foto. Para navegar cabe medir por separado cuánto se amortiza al reutilizar el dispositivo.

## Cómo comparar dos versiones

### Preparación

1. Elegí una base exacta de `prueba-windows/1.1.0` y un cambio aislado. Anotá ambos SHA, versión de compilador, arquitectura y perfil. Si entra otro PR, compará de nuevo con ese cambio en los dos lados.
2. Compilá cada árbol con `tools/compilar.sh --pruebas`. Guardá los ejecutables por separado. Usá el mismo `medidor.exe` para ambos y dejalo en una carpeta de trabajo con subcarpetas `base` y `cambio`, cada una con su `zas.exe`.
3. Registrá CPU, GPU, controlador, Windows, monitor, resolución, Hz, escala, energía, modo de ventana, ubicación del cursor, estado de caché y software que se cargue dentro del visor. En la laptop indicá si está enchufada. Cerrá los visores abiertos y dejá libre la pantalla.
4. Elegí **antes de medir** una combinación principal de equipo, imagen, modo y métrica. Elegí además un control en el que el cambio no debería influir. Al estudiar el compositor, por ejemplo, podés elegir 24 MP con efecto en la laptop y el mismo JPEG con GDI como control.

### Comparación externa en PowerShell

En la carpeta de trabajo, este ejemplo reproduce el esquema del ensayo con efecto. Para las demás rutas cambiá `$modo` a `gdi` o `traslucido`. El nombre de salida debe ser nuevo en cada ejecución.

```powershell
$modo = 'efecto'
$serie = "serie-$modo-$(Get-Date -Format yyyyMMdd-HHmmss)"
$base = (Resolve-Path '.\base\zas.exe').Path
$cambio = (Resolve-Path '.\cambio\zas.exe').Path
.\medidor.exe --solo ComparacionZas --visor "base=$base|--pintor $modo" --visor "cambio=$cambio|--pintor $modo" --completo --corridas 40
if ($LASTEXITCODE -ne 0) { throw 'El medidor no terminó correctamente' }
Copy-Item -LiteralPath '.\resultados' -Destination $serie -Recurse
```

En [medir.rs](../crates/medidor/src/medir.rs), `--solo` filtra los visores ya detectados y cada `--visor` posterior añade una entrada. Verificá que la lista muestre solo `base` y `cambio`. El medidor escribe junto a su ejecutable. Usá una carpeta limpia para evitar mezclar datos de otras series.

- El medidor genera JPEG sintéticos de 12, 24 y 45 MP. Para una serie de 100 MP o archivos reales hace falta preparar otra prueba con una referencia visual detectable. Para rendimiento evitá extrapolar automáticamente a fotos de cámara, escaneos o JPEG progresivos.
- `--detalle` agrega tres aperturas por visor y foto para observar memoria e imagen definitiva. Es una exploración corta. [pantalla.rs](../crates/medidor/src/pantalla.rs) usa Desktop Duplication si está disponible y puede recurrir a GDI. Anotá el método. El recorte de estabilidad requiere duplicación y no equivale a comprobar todos los píxeles.
- El medidor precarga el archivo antes de la serie. La primera apertura puede incluir la carga del programa desde disco. Para medir fotos en frío, preparar una serie aparte que omita la precarga y dejar documentado cómo se distinguió el estado de caché.
- Para comparar con otros visores, conservar las opciones, versiones y condiciones publicadas en [Cómo se mide](medicion.es.md). Identificar por separado el primer cuadro reconocible y el definitivo. No generalizar el puesto obtenido más allá de los equipos, visores y fotos ensayados.

### Diagnóstico interno

El desglose automático del medidor busca un `zas.exe` junto a él y recorre `gdi` y `traslucido`. Para comparar dos binarios concretos o incluir el efecto, pedí el desglose explícitamente. Este ejemplo toma **una muestra de diagnóstico** por binario tras generar las fotos. Los archivos de tiempos acumulan líneas.

```powershell
$foto = (Resolve-Path '.\muestras\zas-24mp.jpg').Path
foreach ($v in 'base','cambio') {
    $exe = (Resolve-Path ".\$v\zas.exe").Path
    $registro = Join-Path $PWD "$serie\etapas-$v-$modo.txt"
    $opciones = '--pintor {0} --tiempos "{1}" "{2}"' -f $modo, $registro, $foto
    $p = Start-Process -FilePath $exe -ArgumentList $opciones -PassThru -Wait
    if ($p.ExitCode -ne 0 -or !(Test-Path $registro)) { throw "Faltan tiempos de $v" }
    Get-Content $registro -Tail 1
}
```

[tiempos.rs](../crates/zas/src/tiempos.rs) expresa las marcas desde la creación del proceso en ms. Los campos `dura_` son duraciones. La tabla resume cómo interpretarlas en esta base.

| Dato | Qué permite investigar | Precaución |
|---|---|---|
| `inicio`, `iconos`, `creada`, `ventana`, `tapada` | Arranque y disponibilidad de la ventana | `tapada` se registra también al decidir que no se usará ese camino |
| `dura_leer`, `dura_decodificar`, `dura_ajustar` | Trabajo del cargador | Se solapa con la ventana. El ajuste de las franjas puede estar dentro de la decodificación |
| `gpu` y `foto` | Momento en que la aplicación recibió recursos y pudo empezar a presentar | `foto` depende de las esperas de presentación. Si se mostró antes un aviso de espera, la secuencia puede ser otra |
| `inicio_efecto` y `vuelo_compositor` | Solicitud y fin del camino animado por compositor | Una ruta por procesador puede registrar `vuelo_procesador`. Separar los casos |
| `pintado` y `compuesto` | Fin de la presentación y espera posterior en una ejecución instrumentada | Con efecto incluyen el vuelo. La medida externa empieza antes de lanzar el proceso |

Calcular las diferencias **dentro de cada apertura** y agruparlas después. No sumar etapas solapadas. Para estimar cuánto cuesta instrumentar, repetir un control con las marcas desactivadas. En una foto lenta, conservar el caso en los resultados externos aunque falte una marca interna.

### Cómo decidir

- Publicar cada apertura, versión, foto, modo, orden, fallos y método. Separar la primera ronda, comparar medianas y P95 y dar el número de pares favorables. Para cada par calcular `cambio − base`. Una diferencia negativa favorece el cambio. La mediana de las diferencias puede diferir de la diferencia entre medianas.
- El medidor imprime P95 cuando quedan al menos 20 observaciones válidas. Para explorar P99, ampliar a cientos de aperturas y publicar el tamaño de muestra y el cálculo por separado. Con 39 valores, un P99 por rango más cercano coincide con el máximo.
- Si el resultado está cerca de la variación habitual, hacer una comparación de la base contra sí misma y repetir la serie en otra sesión. Si la mediana mejora y P95 empeora, informar ambos y revisar los casos lentos. Una ganancia de una fracción de ms en un bucle puede justificar seguir investigando, aunque todavía sea insuficiente para afirmar que el usuario ve la imagen antes.
- Comprobar la ruta de uso diario y una ruta de control. Tras combinar dos PR, repetir contra la base común. Los ahorros que eliminan la misma espera se pueden solapar.
- Si el experimento falla, conservar la hipótesis, el motivo del descarte y qué observación justificaría volver a intentarlo. Evitar que una vía experimental sin ganancia demostrada se quede activa por defecto.

### Comprobación de píxeles y estabilidad

1. Comparar por separado contra el código base y contra `v1.0.0`. Para el núcleo, usar las mismas entradas, destino, orientación y fondo. Comparar dimensiones y bytes del mapa. Ante una diferencia, guardar la primera coordenada distinta y los valores esperados y obtenidos.
2. Para presentación, capturar el área de la foto ya estable, con el mismo monitor, DPI, fondo y tamaño. Verificar que la foto haya llegado antes de comparar para descartar dos capturas vacías iguales. Revisar aparte las barras, la transparencia y la secuencia de apertura. Con animaciones comparar el mismo cuadro lógico.
3. Cubrir la matriz que afecte el cambio. Incluir dimensiones impares, bordes entre franjas, JPEG progresivo y con reinicios, EXIF, ICC, CMYK, alfa, archivo truncado, cancelación, poco presupuesto y dispositivo lento. Si se modifica el núcleo JPEG, sumar `tools/fuzz.sh 60 jpeg abrir` y las pruebas de equivalencia del repositorio.
4. Ejecutar `tools/compilar.sh --pruebas` y `tools/probar-wine.sh`. Para Wine, preparar la muestra de 24 MP si falta con `tools/en-docker.sh cargo run --release --locked -p medidor -- muestras`. Usar el [flujo Windows](../.github/workflows/windows.yml) para las [pruebas funcionales](../tools/probar-windows.ps1), el [parpadeo](../tools/probar-parpadeo.ps1) y los [formatos](../tools/probar-formatos.ps1). Los guiones de Windows cambian preferencias y están pensados para un escritorio de pruebas.
5. Si falla una prueba, repetir el mismo caso en la base y conservar ambos registros. Si Windows deja otra aplicación al frente, guardar la captura y registrar la ventana activa para distinguir una obstrucción del escritorio de una imagen incorrecta. Una falla de la base necesita seguimiento propio. Los tiempos de Wine sirven para depurar su ejecución, nunca para clasificar el rendimiento de Windows.

## Plantilla para el próximo PR

Copiar y completar lo relevante. Un tema por PR contra `prueba-windows/1.1.0`.

```markdown
### Hipótesis y alcance
- Quiero adelantar ___ porque observé ___ en ___.
- Comparo el commit ___ con ___ y mantengo fijo ___.
- La ruta afectada es ___. La ruta de control es ___.

### Qué se midió
- Equipo, SO, CPU, GPU, controlador, resolución, Hz, escala y energía.
- Foto, dimensiones, bytes, formato, modo, caché y posición inicial.
- Método externo, marcas internas, rondas, calentamiento y orden.

| Caso | Mediana antes → después | P95 antes → después | Pares favorables | Fallos |
|---|---|---|---|---|
| Principal | | | | |
| Control | | | | |

### Evidencia y decisión
- Imagen definitiva, pico de memoria y primera interacción.
- Comparación de píxeles con 1.0.0 y la base. Casos cubiertos y pendientes.
- CSV, capturas, comandos, pruebas y enlaces a las ejecuciones.
- Resultado que contradice la hipótesis o limita su alcance.
- Recomiendo integrar, repetir o descartar porque ___.
```
