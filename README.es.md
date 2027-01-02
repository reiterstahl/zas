<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="arte/zas-animado-fondo-oscuro.svg">
  <img src="arte/zas-animado.svg" width="360" alt="Zas">
</picture>

**Doble clic. Zas. Ahí está tu foto.**

Un visor de imágenes sencillo para Windows, Mac y Linux, con una sola obsesión: que la foto aparezca *ya*.

[![Rust](https://img.shields.io/badge/Rust-2024-FF4F2E?style=flat-square&labelColor=343840&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Windows 10 o posterior](https://img.shields.io/badge/Windows-10%20%7C%2011-FF4F2E?style=flat-square&labelColor=343840)](https://github.com/reiterstahl/zas/releases/latest)
[![macOS 12 o posterior, beta](https://img.shields.io/badge/macOS-12%2B%20beta-FF4F2E?style=flat-square&labelColor=343840&logo=apple&logoColor=white)](https://github.com/reiterstahl/zas/releases)
[![Linux, beta](https://img.shields.io/badge/Linux-beta-FF4F2E?style=flat-square&labelColor=343840&logo=linux&logoColor=white)](https://github.com/reiterstahl/zas/releases)
[![Direct3D 11](https://img.shields.io/badge/Dibujo-Direct3D%2011-FF4F2E?style=flat-square&labelColor=343840)](https://learn.microsoft.com/windows/win32/direct3d11/atoc-dx-graphics-direct3d-11)
[![Última versión](https://img.shields.io/github/v/release/reiterstahl/zas?style=flat-square&label=Versi%C3%B3n&color=FF4F2E&labelColor=343840)](https://github.com/reiterstahl/zas/releases/latest)
[![Licencia GPL-3.0](https://img.shields.io/badge/Licencia-GPL--3.0-FF4F2E?style=flat-square&labelColor=343840)](LICENSE)

Hermano de **[Pidi](https://github.com/reiterstahl/pidi)**, el lector de PDF, y **[Mausi](https://github.com/reiterstahl/mausi)**, que mantiene el cursor a la misma altura entre monitores.

**[⬇ Descargar Zas 1.9.0 para Windows (.exe, 2,3 MB)](https://github.com/reiterstahl/zas/releases/download/v1.9.0/Instalar-Zas-1.9.0.exe)**

**[zas.centeran.com](https://zas.centeran.com/es/)** · [Para Mac (beta)](https://github.com/reiterstahl/zas/releases/tag/v1.9.0-mac-beta) · [Para Linux (beta)](https://github.com/reiterstahl/zas/releases/tag/v1.9.0-linux-beta) · [Versión portable](https://github.com/reiterstahl/zas/releases/download/v1.9.0/Zas-portable-1.9.0.zip) · [Todas las versiones](https://github.com/reiterstahl/zas/releases)

[English](README.md) · **Español**

</div>

![Una foto que crece desde el doble clic hasta llenar la pantalla](docs/img/apertura.png)

## Sitio web

**[zas.centeran.com](https://zas.centeran.com/es/)** cuenta la historia a medida que bajás: la carrera contra otros diez visores, cómo se decodifica una foto por franjas y los archivos dañados que Zas tiene que soportar. Está en español y en inglés.

[![Sitio web de Zas: zas.centeran.com](docs/img/sitio-es.jpg)](https://zas.centeran.com/es/)

## La meta

**Hacer el visor de imágenes más rápido del mundo.**

Es una meta, no una afirmación. Lo vamos a decir recién cuando lo demuestre una [medición pública que cualquiera pueda repetir](docs/medicion.es.md). Esa herramienta ya es parte de este repositorio.

## Resultados

Milisegundos desde que se lanza el visor hasta que la foto está en pantalla. Menos es mejor.

**PC de escritorio:** Ryzen 9 9900X, GeForce RTX 4070 Ti SUPER, 3840×2160 a 240 Hz

| Visor | 12 MP | 24 MP | 45 MP | 12 MP, vertical de celular |
|---|---:|---:|---:|---:|
| **Zas 1.3.1** | **41** | **43** | **45** | **38** |
| Zas 1.3.1, con fondo traslúcido | 89 | 89 | 87 | 84 |
| Zas 1.3.1, con efecto de apertura | 92 | 92 | 91 | 88 |
| IrfanView 4.73 | 177 | 214 | 290 | 202 |
| Honeyview 5.53 | 224 | 259 | 293 | 231 |
| JPEGView 1.4.06 | 181 | 276 | 418 | 177 |
| QuickView 6.59.2.1 | 299 | 302 | 430 | 285 |
| qView 7.1 | 258 | 317 | 444 | 262 |
| nomacs 3.22.6 | 268 | 329 | 453 | 272 |
| FastStone 8.5 | 278 | 390 | 408 | 307 |
| XnView MP 1.12.4 | 382 | 424 | 500 | 400 |
| ImageGlass 10.1.0.1221 | 496 | 446 | 527 | 471 |
| Fotos de Windows 2608.1401.21.0 | 734 | 737 | 717 | 740 |

**Laptop de 2020:** Core i7-10875H, GeForce RTX 2060 Max-Q, 3840×2400 a 60 Hz, enchufada

| Visor | 12 MP | 24 MP | 45 MP |
|---|---:|---:|---:|
| **Zas 1.0.0** | **118** | **147** | **151** |
| Zas 1.0.0, con fondo traslúcido | 123 | 151 | 155 |
| Zas 1.0.0, con efecto de apertura | 223 | 212 | 226 |
| JPEGView 1.4.06 | 194 | 332 | 471 |
| QuickView 6.59.2.1 | 228 | 370 | 435 |
| Honeyview 5.53 | 337 | 419 | 582 |
| IrfanView 4.73 | 325 | 469 | 634 |
| XnView MP 1.12.4 | 440 | 516 | 672 |
| nomacs 3.22.6 | 508 | 658 | 922 |
| qView 7.1 | 522 | 661 | 998 |
| ImageGlass 10.1.0.1221 | 694 | 687 | 692 |
| FastStone 8.5 | 499 | 743 | 728 |
| Fotos de Windows 2608.1401.21.0 | 1066 | 1059 | 1058 |

**Laptop de gama de entrada:** Core i3-4030U de 2014 con dos núcleos, 8 GB de memoria, 1366×768 a 60 Hz, enchufada

| Visor | 12 MP | 24 MP | 45 MP | 12 MP, vertical de celular |
|---|---:|---:|---:|---:|
| **Zas 1.3.0** | **139** | **188** | **337** | **128** |
| Zas 1.3.0, con fondo traslúcido | 154 | 227 | 379 | 150 |
| Zas 1.3.0, con efecto de apertura | 194 | 246 | 339 | 170 |
| QuickView 6.59.2.1 | 279 | 595 | 553 | 278 |
| JPEGView 1.4.06 | 366 | 595 | 1034 | 367 |
| FastStone 8.5 | 615 | 724 | 1147 | 696 |
| XnView MP 1.12.4 | 638 | 762 | 1100 | 868 |
| Honeyview 5.53 | 586 | 804 | 954 | 601 |
| ImageGlass 10.1.0.1221 | 923 | 948 | 877 | 868 |
| qView 7.1 | 651 | 1009 | 1542 | 693 |
| nomacs 3.22.6 | 780 | 1073 | 1634 | 826 |
| Fotos de Windows 2026.11120.10001.0 | 1498 | 1507 | 1566 | 1528 |
| ImageGlass 8.7.10.26 | 3114 | 3924 | 5190 | 3346 |

Las dos primeras tienen Windows 11, y la tercera, Windows 10. La laptop de 2020 se midió el 25 de diciembre de 2026; la de gama de entrada, el 26, y la PC de escritorio, el 27. Cada número es la mediana de entre 10 y 60 aperturas de un JPEG que ya estaba en la caché de archivos de Windows; la primera apertura de cada visor no se cuenta. Ninguna de las 6.989 aperturas falló, contando las de abajo.

### Otros formatos

Otra vez la PC de escritorio, el 26 de diciembre, con tres versiones de Zas que se turnan y las opciones de fábrica:

| Foto | Zas 1.0.0 | Zas 1.2.0 | Zas 1.3.0 |
|---|---:|---:|---:|
| JPEG vertical de celular, 12 MP | 63 | 50 | **40** |
| JPEG progresivo, 12 MP | 145 | 58 | **58** |
| JPEG progresivo, 24 MP | 235 | 85 | **84** |
| JPEG progresivo, 45 MP | 390 | 132 | **131** |
| PNG, 12 MP | 106 | 84 | **80** |
| PNG, 24 MP | 173 | 136 | **133** |
| WebP, 12 MP | 279 | 149 | **149** |
| WebP, 24 MP | 536 | 273 | **263** |

La 1.3.1 tarda lo mismo que la 1.3.0: medidas por turnos el 27 con las fotos de 24 MP, dio 85 ms con el JPEG progresivo, 135 con el PNG y 271 con el WebP, contra 86, 134 y 271.

Lo mismo en la laptop de gama de entrada, mediana de 14 aperturas:

| Foto | Zas 1.0.0 | Zas 1.2.0 | Zas 1.3.0 |
|---|---:|---:|---:|
| JPEG vertical de celular, 12 MP | 160 | 145 | **125** |
| JPEG progresivo, 12 MP | 494 | 255 | **256** |
| PNG, 12 MP | 471 | 329 | **276** |
| WebP, 12 MP | 1322 | 620 | **475** |
| JPEG, 45 MP | 350 | 314 | **318** |

Y los SVG, en la PC de escritorio, el 28 de diciembre, con la versión 1.4.0:

| Dibujo | Hasta que está en pantalla |
|---|---:|
| Cuatro cuadrados | 42 |
| Cuatro cuadrados y una palabra | 48 |
| [Tigre](https://commons.wikimedia.org/wiki/File:Ghostscript_Tiger.svg), 69 KB | 44 |
| Mapa del mundo, 1,1 MB | 60 |
| Tabla periódica, con 975 textos | 79 |

Estos tiempos los toma el propio Zas, no el medidor: mediana de 11 o 15 aperturas. Para los textos hace falta la lista de fuentes instaladas, y esta PC tiene más de mil: el primer dibujo con textos después de encenderla puede tardar entre uno y tres segundos.

Los otros visores todavía no se midieron con estos formatos.

Todas las mediciones: Zas 1.4.0 en la PC de escritorio, contra [la 1.3.1 y la 1.3.4](docs/resultados/2026-12-28-zas-1.4.0-ryzen-9900x-versiones.csv), la [repetición](docs/resultados/2026-12-28-zas-1.4.0-ryzen-9900x-repeticion.csv) y con [SVG](docs/resultados/2026-12-28-zas-1.4.0-ryzen-9900x-svg.csv) · Zas 1.3.1 en la PC de escritorio, contra [los otros visores](docs/resultados/2026-12-27-zas-1.3.1-ryzen-9900x.csv), contra [Fotos de Windows](docs/resultados/2026-12-27-zas-1.3.1-ryzen-9900x-fotos.csv), contra [la 1.2.0 y la 1.3.0](docs/resultados/2026-12-27-zas-1.3.1-ryzen-9900x-versiones.csv) y con [otros formatos](docs/resultados/2026-12-27-zas-1.3.1-ryzen-9900x-formatos.csv) · Todos los visores: [laptop de 2020](docs/resultados/2026-12-25-zas-1.0.0-i7-10875h.csv) y [laptop de gama de entrada](docs/resultados/2026-12-26-zas-1.3.0-i3-4030u.csv) · Versiones de Zas en la laptop de gama de entrada: [opciones de fábrica](docs/resultados/2026-12-26-zas-1.3.0-i3-4030u-versiones.csv) · Imagen definitiva y memoria: [escritorio](docs/resultados/2026-12-25-zas-1.0.0-ryzen-9900x-detalle.csv) · [laptop](docs/resultados/2026-12-25-zas-1.0.0-i7-10875h-detalle.csv) · [Cómo se mide](docs/medicion.es.md)

**Para leerlos con cuidado:**

- Son tres PC y once visores más, diez en cada una. Hay otros visores, y muchas otras computadoras.
- En la PC de escritorio todo se midió la misma mañana, en tres tandas seguidas. Los números de Zas con las opciones de fábrica juntan sus 60 aperturas por foto; en la tanda de los otros visores, sola, dio 38, 43, 45 y 38 ms. Fotos de Windows se midió aparte, unos minutos después, por turnos con Zas.
- La 1.2.0, la 1.3.0 y la 1.3.1 tardan lo mismo ahí: 43 ms las tres con la foto de 24 MP, medidas por turnos. La tarde anterior, con una máquina virtual abierta, la 1.2.0 y la 1.3.0 habían tardado 48.
- La 1.4.0 tarda lo mismo que la 1.3.1. El 28, por turnos con la foto de 24 MP, la 1.3.1 tardó 43 ms, y la 1.3.4 y la 1.4.0, 42. La tabla conserva los números del 27, el día en que se midieron los otros visores. En la primera de esas dos tandas, la 1.4.0 era todavía una versión de prueba que leía más despacio las fuentes de los SVG; el resto era igual.
- En la laptop de 2020 todavía no se midió ninguna versión posterior a la 1.0.0.
- La apertura más rápida de la 1.4.0 tardó 30 ms, con la foto vertical de 12 MP en la PC de escritorio. Las tablas muestran la mediana, que es lo que podés esperar.
- El efecto de apertura tiene un costo: en la laptop de 2020, JPEGView muestra la foto de 12 MP antes que Zas con el efecto activado.
- Con el efecto de apertura, el tiempo termina cuando la foto ya es lo bastante grande para reconocerla, mientras todavía crece. El efecto termina unos 0,3 segundos después de lanzar Zas en la PC de escritorio y 0,4 en la laptop de 2020.
- Zas no es el que menos memoria usa: la 1.0.0 llega a entre 190 y 330 MB con estas fotos. Honeyview no pasa de 40 MB.
- Todos los programas arrancan de cero, también Fotos de Windows, que puede abrir más rápido si Windows ya la tiene en memoria.
- La PC de escritorio usa MacType y Windhawk, que se cargan dentro de otros programas, Zas incluido, y pueden sumarles algo de tiempo.
- La laptop de 2020 además tenía instalado ImageGlass 9.5. Fue más lento que el 10.1, así que la tabla muestra el 10.1; los dos están en el archivo.
- Nosotros hacemos Zas y nosotros hicimos la prueba. El medidor viene con la versión portable, así que podés comprobarlo en tu PC.

Corridas anteriores, en la PC de escritorio: Zas 1.3.0 con las [opciones de fábrica](docs/resultados/2026-12-26-zas-1.3.0-ryzen-9900x.csv), la [repetición](docs/resultados/2026-12-26-zas-1.3.0-ryzen-9900x-repeticion.csv) y con el [efecto de apertura](docs/resultados/2026-12-26-zas-1.3.0-ryzen-9900x-efecto.csv), [Zas 1.0.0 contra los otros visores](docs/resultados/2026-12-25-zas-1.0.0-ryzen-9900x.csv), Zas 1.2.0 con las [opciones de fábrica](docs/resultados/2026-12-26-zas-1.2.0-ryzen-9900x.csv) y con el [efecto de apertura](docs/resultados/2026-12-26-zas-1.2.0-ryzen-9900x-efecto.csv), [Zas 0.4.3](docs/resultados/2026-12-24-zas-0.4.3.csv), [Zas 0.4.2](docs/resultados/2026-12-24-zas-0.4.2.csv) y [Zas 0.4.1](docs/resultados/2026-12-24-zas-0.4.1.csv). En la de la 0.4.1, ASUS GPU Tweak III se cargaba dentro de todos los visores y alargó todos los tiempos.

## La consigna

**Si no ayuda a ver la foto, queda afuera.**

- Abrir, zoom, siguiente, cerrar. Nada más.
- Sin edición, sin catálogo, sin nube, sin cuentas.
- Sin ninguna conexión a Internet: tus fotos no salen de tu computadora.
- Nada puede demorar la primera imagen. Ni siquiera nuestro propio logo.

## Qué hace

- **Galería:** recorré la carpeta con las flechas. Las fotos vecinas se cargan por adelantado.
- **Zoom:** rueda hacia el cursor, arrastrar para moverse y doble clic para el tamaño real.
- **Formatos:** JPEG, PNG, WebP, GIF, BMP, HEIC, AVIF y SVG. Los GIF, WebP, PNG y SVG animados se mueven, y desde el menú elegís si se repiten.
- **SVG dibujados para tu pantalla**, con sus textos, y nítidos hasta los 8192 píxeles al ampliarlos. Zas nunca abre otros archivos ni sitios a los que apunte un dibujo, ni ejecuta sus programas.
- **Copiar y pegar:** <kbd>Ctrl</kbd>+<kbd>C</kbd>, o <kbd>⌘</kbd>+<kbd>C</kbd> en Mac, copia la imagen entera, a tamaño real y girada como la ves, para pegarla en otro programa. Lo transparente sigue transparente si el otro programa lo admite, y si no, queda blanco. Se puede pegar aunque ya hayas cerrado Zas.
- **Colores fieles:** los perfiles de color incluidos en la foto, como el Display P3 de los iPhone, se convierten a sRGB.
- **Fotos de celular siempre derechas**, gracias a la orientación EXIF.
- **Pantalla completa o ventana:** la ventana se mueve arrastrándola desde cualquier parte de la foto. Zas recuerda el último modo, lugar y tamaño.
- **El fondo a tu gusto:** elegí el color y cuánto se deja ver el escritorio.
- **Efecto de apertura (opcional):** la foto crece desde donde hiciste doble clic. En Windows la anima el propio sistema, a la frecuencia de tu monitor.
- **Tu versión a mano:** la muestra el último renglón del menú del clic derecho, y al tocarlo se abre en el navegador una página que dice si hay una más nueva. Zas nunca se conecta.
- **Liviano:** un programa de unos 6 MB con un instalador de 2,3 MB.

![Zas mostrando una foto a pantalla completa, con su nombre y posición en la carpeta](docs/img/galeria.jpg)

## Estado

**Estable:** versión 1.9.0 para Windows. Para Mac y Linux hay betas. Cada versión se prueba en un Windows real antes de publicarla. Si algo no anda como debería, contalo en [Issues](https://github.com/reiterstahl/zas/issues). Si es un problema de seguridad, [avisanos en privado](SECURITY.md#seguridad).

El visor y el instalador siguen el idioma de Windows: español, o inglés para cualquier otro. También se elige desde el menú.

## Instalar

Necesita Windows 10 o posterior, de 64 bits.

1. Descargá `Instalar-Zas-1.9.0.exe` desde [Releases](https://github.com/reiterstahl/zas/releases) y ejecutalo. Se instala solo para tu usuario y no pide permisos de administrador.
2. Elegí si querés el efecto de apertura.
3. En la última página, dejá marcado **Elegir Zas como visor predeterminado**. Se abre la Configuración de Windows para que lo confirmes: Windows no permite que ningún programa lo haga por su cuenta.

También está en la [Microsoft Store](https://apps.microsoft.com/detail/9NP0B3XFZH30), como **Zas Image Viewer**: ahí se instala sin advertencias y se actualiza sola. Con el instalador, las fotos abren un poco más rápido: en una PC con Windows 11, con una foto de 24 MP en 4K, la de la Store tardó unos 20 ms más por apertura (66 ms contra 44).

Con [winget](https://learn.microsoft.com/es-es/windows/package-manager/winget/): `winget install Centeran.Zas`. Puede ir algunas versiones atrás.

El instalador no tiene firma digital, así que SmartScreen puede mostrar una advertencia. También hay una versión portable, `Zas-portable-1.9.0.zip`: descomprimila y soltá una foto sobre `zas.exe`.

### Mac (beta)

Para macOS 12 o posterior, con Apple Silicon o Intel. Descargá `Zas-1.9.0-mac.dmg` desde [la página de la beta](https://github.com/reiterstahl/zas/releases/tag/v1.9.0-mac-beta) y arrastrá Zas a Aplicaciones. La beta no tiene firma de Apple, así que macOS la bloquea la primera vez: el archivo `Leeme - Read me.txt`, dentro de la descarga, explica cómo abrirla.

Se probó en macOS 15 y 26, en las máquinas de GitHub. Las opciones de fondo y el efecto de apertura todavía no están en Mac.

### Linux (beta)

Para distribuciones de 64 bits (x86-64) con glibc 2.28 o posterior, en Wayland y X11. Desde [la página de la beta](https://github.com/reiterstahl/zas/releases/tag/v1.9.0-linux-beta):

- **Debian, Ubuntu y derivadas:** descargá `zas_1.9.0_amd64.deb` e instalalo con `sudo apt install ./zas_1.9.0_amd64.deb`.
- **Las demás:** descargá `Zas-linux-1.9.0-x86_64.tar.gz`, descomprimilo donde quieras y abrí `bin/zas`.

Se probó en Zorin OS 18 con GNOME, en una máquina virtual, y en pantallas virtuales con KDE Plasma, GNOME 48, Openbox, Sway y Weston, en KDE y GNOME con escalas del 100 al 200 %. Todavía no se probó en una PC física con Linux.

En Wayland, el fondo traslúcido se ve solo en ventana: a pantalla completa, el sistema pone negro detrás. En X11 se ve también a pantalla completa, si el escritorio mezcla las ventanas, como hacen GNOME y KDE.

#### HEIC y AVIF en Linux

Zas los abre con la libheif de tu distribución. Con el `.deb` suele instalarse sola; si falta algo, Zas te dice qué paquete instalar. Fedora no incluye el decodificador de HEIC: lo trae `libheif-freeworld`, de [RPM Fusion](https://rpmfusion.org).

### HEIC y AVIF en Windows

Zas los abre con los decodificadores de Windows. Windows 11 suele traerlos; si falta alguno, Zas te dice cuál instalar desde Microsoft Store:

| Formato | Extensiones necesarias |
|---|---|
| HEIC | [HEIF Image Extension](https://apps.microsoft.com/detail/9pmmsr1cgpwg) (gratis) y [HEVC Video Extensions](https://apps.microsoft.com/detail/9nmzlz57r3t7) (paga) |
| AVIF | [HEIF Image Extension](https://apps.microsoft.com/detail/9pmmsr1cgpwg) y [AV1 Video Extension](https://apps.microsoft.com/detail/9mvzqvxjbq9v) (las dos gratis) |

Windows no entrega la transparencia de estos dos formatos: las partes transparentes se ven negras.

## Privacidad

Zas no junta ni manda ningún dato. No se conecta a Internet, no pide permisos de administrador y no cambia tus imágenes. Solo lee la imagen que abrís y las otras de su carpeta. Lo único que guarda son tus opciones; en Windows, se borran al desinstalarlo. El menú puede abrir una página en tu navegador, y solo si lo tocás.

## Controles

| Para | Teclado | Ratón |
|---|---|---|
| Siguiente / anterior | <kbd>→</kbd> <kbd>←</kbd>, <kbd>Espacio</kbd> / <kbd>Retroceso</kbd>, <kbd>AvPág</kbd> / <kbd>RePág</kbd> | Botones laterales |
| Primera / última | <kbd>Inicio</kbd> / <kbd>Fin</kbd> | |
| Zoom | <kbd>+</kbd> <kbd>-</kbd> | Rueda |
| Tamaño real / ajustar | <kbd>1</kbd> / <kbd>0</kbd> | Doble clic alterna |
| Moverse por una foto ampliada | | Arrastrar |
| Mover la ventana | | Arrastrar la foto sin ampliar, o la barra de título |
| Girar en el sentido del reloj (el archivo no cambia) | <kbd>R</kbd> | |
| Pantalla completa / ventana | <kbd>F</kbd> o <kbd>F11</kbd> | A pantalla completa, un clic fuera de la foto |
| Efecto de apertura sí / no | <kbd>E</kbd> | |
| Copiar la imagen | <kbd>Ctrl</kbd>+<kbd>C</kbd> | Menú de opciones |
| Abrir otra imagen | <kbd>Ctrl</kbd>+<kbd>O</kbd> | Soltarla sobre la ventana |
| Menú de opciones | <kbd>Menú</kbd> o <kbd>Mayús</kbd>+<kbd>F10</kbd> | Clic derecho |
| Cerrar | <kbd>Esc</kbd> | |

## Opciones

Clic derecho en cualquier parte de la foto. Los cambios se ven en el momento y quedan guardados.

| Opción | Para elegir | De fábrica |
|---|---|---|
| Transparencia del fondo | Ninguna, 20 %, 40 %, 60 %, 80 % | Ninguna |
| Color del fondo | Tinta de Zas, negro, gris, blanco o cualquier otro | Tinta de Zas |
| Al abrir una foto | Como la última vez, siempre a pantalla completa, siempre en ventana | Como la última vez |
| Repetir la animación | Sí, no. Aparece solo si la imagen se mueve | Los GIF, WebP y PNG se repiten; los SVG hacen lo que diga cada uno |
| Efecto de apertura | Sí, no | No |
| Preparar la primera foto | Sí, no. Solo en Windows, y no aparece en la versión de la Microsoft Store | No |
| Idioma | El de Windows, español, inglés | El de Windows |

La transparencia y el efecto de apertura suman unas centésimas de segundo.

**Preparar la primera foto.** Microsoft Defender revisa Zas entero antes de dejarlo arrancar, y lo vuelve a hacer al reiniciar la PC y cada vez que se actualiza. Esa espera la paga la próxima foto. Con esta opción, una tarea de Windows ejecuta Zas un instante al iniciar sesión y cuando Defender termina de arrancar o de actualizarse. No muestra nada ni queda en memoria. En una máquina virtual con Windows 11, la primera foto después de cada uno de tres reinicios tardó entre 73 y 75 ms, contra 182 a 268 sin preparar. Al apagar la opción se borra la tarea, y al desinstalar también. Si usás la versión portable, apagala antes de borrar la carpeta.

## Por qué es rápido

1. **Nunca decodifica de más.** Un JPEG se puede decodificar directamente a 1/2, 1/4 o 1/8 de su tamaño: Zas elige el menor que todavía cubre la pantalla.
2. **Decodifica un mismo JPEG con todos los núcleos.** El formato es una sola tira, sin marcas para saltar. Zas encuentra en paralelo dónde empieza cada franja y las decodifica todas a la vez. El resultado es idéntico, píxel por píxel, al de leerlo en orden. Los JPEG progresivos guardan la foto en unas diez pasadas; Zas las decodifica todas a la vez, cada una unas filas detrás de la que necesita.
3. **Todo empieza a la vez.** La foto ya se está decodificando mientras se crea la ventana.
4. **El primer cuadro no espera a la tarjeta gráfica.** Con las opciones de fábrica se pinta con GDI. Con transparencia o con el efecto, empieza con WARP, el motor por software que trae Windows, que está listo mucho antes. La GPU se prepara con la foto ya a la vista y después toma la posta.
5. **La primera foto va primero.** La tarjeta gráfica y las fotos vecinas esperan a que esté en pantalla, así una foto pesada tiene todo el procesador. Después, las vecinas se decodifican en segundo plano, y la siguiente ya está lista.
6. **Las bibliotecas se cargan al usarlas.** Direct3D, Direct2D y DirectWrite no se cargan al arrancar.

## Cómo lo probamos

De nada sirve ser rápido si una foto se ve mal o un archivo dañado cierra el visor. Por esto pasó Zas, hasta la versión 1.9.0:

| Prueba | Qué comprueba | Resultado |
|---|---|---|
| Fotos reales | 129 JPEG de cámaras y celulares reales, comparados con [Pillow](https://python-pillow.org), un decodificador independiente: tamaño, orientación y colores | Coinciden las 129 |
| Archivos al azar | Más de 27 millones de archivos dañados o inventados contra los decodificadores | Encontró un PNG dañado que podía cerrar Zas. Corregido, y no volvió a fallar |
| SVG maliciosos | 21 dibujos chicos hechos para agotar la memoria o no terminar nunca, y otros que apuntan a archivos de afuera | Todos rechazados o dibujados en una fracción de segundo, y no se abre nada de afuera |
| JPEG en paralelo | Cada franja decodificada en varios núcleos contra la misma foto decodificada de corrido | Idénticas, píxel por píxel |
| Windows real | Instala, abre, amplía, gira, mueve la ventana y desinstala, como lo haría una persona, en Windows Server. HEIC, AVIF, perfiles de color y animaciones, también en Windows 11 | Pasa |
| Parpadeo | Mira la pantalla durante 48 aperturas, con cada fondo y efecto, y con una tarjeta gráfica lenta | Sin parpadeos |
| Bibliotecas plantadas | Deja copias de 26 bibliotecas de Windows junto al programa, para ver si Zas carga alguna en vez de las del sistema | Ninguna |
| Velocidad | La 1.9.0 contra la 1.8.0, en máquinas virtuales de GitHub, desde que se lanza hasta que la foto está en pantalla | Tarda más o menos lo mismo, con y sin el efecto de apertura |

La prueba con archivos al azar se repite todas las semanas. Está todo en este repositorio: en [Compilar](#compilar) se explica cómo repetirla.

## Tecnologías

| Tecnología | Para qué se usa |
|---|---|
| [Rust](https://www.rust-lang.org) | Todo el programa, compilado a código nativo, sin runtime ni framework de interfaz |
| [windows-rs](https://github.com/microsoft/windows-rs) | Acceso directo a la API de Windows |
| Win32 y GDI | Ventana, teclado y ratón, menú y primer cuadro |
| Direct3D 11, Direct2D y DirectWrite | Zoom, desplazamiento, textos y logo animado |
| DirectComposition | Fondo traslúcido y efecto de apertura |
| [libjpeg-turbo](https://libjpeg-turbo.org) | Decodificación de JPEG con instrucciones SIMD |
| [image](https://github.com/image-rs/image) | PNG, WebP, GIF y BMP |
| [resvg](https://github.com/linebender/resvg) | SVG. Las animaciones las calcula Zas |
| [moxcms](https://github.com/awxkee/moxcms) | Perfiles de color |
| Windows Imaging Component | HEIC y AVIF en Windows |
| [libheif](https://github.com/strukturag/libheif) | HEIC y AVIF en Linux, la que trae el sistema |
| [NSIS](https://nsis.sourceforge.io) | Instalador |
| [wayland-rs](https://github.com/Smithay/wayland-rs) y [x11rb](https://github.com/psychon/x11rb) | Ventana, teclado y ratón en Linux, sin GTK ni Qt |
| Docker, MinGW-w64 y Wine | Compilar y probar para Windows desde Linux |

## Estructura

| Carpeta | Contenido |
|---|---|
| `crates/nucleo` | Núcleo: decodificación, escalado, galería y zoom. No depende del sistema operativo: lo comparten Windows, Mac y Linux |
| `crates/zas` | El visor para Windows |
| `crates/mac` | El visor para Mac |
| `crates/linux` | El visor para Linux |
| `crates/medidor` | La herramienta de medición |
| `instalador` | Guion del instalador |
| `arte` | Logo, icono y animación |
| `tienda` | [El paquete para la Microsoft Store](docs/tienda.md) |
| `tools` | Compilación y pruebas |

## Compilar

Solo hacen falta Linux y Docker:

```bash
tools/compilar.sh --pruebas   # pruebas, clippy y compilación; deja todo en dist/
tools/probar-wine.sh          # usa el visor y el instalador en Wine y guarda capturas
tools/fuzz.sh 60              # le da archivos al azar a los decodificadores durante 60 segundos
tools/linux/empaquetar.sh     # compila la versión para Linux, en .deb y .tar.gz
```

Wine no tiene compositor: el fondo traslúcido y el efecto de apertura se comprueban en un Windows real, junto con HEIC, AVIF, los perfiles de color y las animaciones, con el [flujo «Windows»](.github/workflows/windows.yml), que se lanza desde la pestaña Actions.

`tools/fotos/bajar.py` baja de Wikimedia Commons fotos de cámaras y celulares reales, y `tools/fotos/comparar.py` comprueba que Zas las muestre igual que Pillow.

Los tiempos de Wine no dicen nada sobre Windows. Para números de verdad, ver [Cómo se mide](docs/medicion.es.md).

## Hoja de ruta

- [x] Prototipo y herramienta de medición
- [x] Galería, zoom, formatos y orientación
- [x] Instalador y efecto de apertura opcional
- [x] Modo ventana, menú de opciones y fondo traslúcido
- [x] Interfaz en español e inglés
- [x] Decodificar más rápido los JPEG grandes
- [x] Imágenes animadas y perfiles de color
- [x] HEIC y AVIF
- [x] SVG
- [x] Primera comparación publicada, contra diez visores
- [x] Pruebas con archivos al azar y con fotos de cámaras y celulares reales
- [x] Segunda comparación, también en una laptop más modesta
- [x] [Sitio web](https://zas.centeran.com/es/)
- [x] [Primera beta para macOS](https://github.com/reiterstahl/zas/releases/tag/v1.3.2-mac-beta)
- [x] SVG animados
- [x] [Primera beta para Linux](https://github.com/reiterstahl/zas/releases/tag/v1.5.0-linux-beta)
- [ ] Versión estable para macOS
- [ ] Versión estable para Linux

## Licencia

Zas es software libre bajo la [GPL-3.0](LICENSE): podés usarlo, estudiarlo, compartirlo y modificarlo. Si distribuís tu propia versión, tenés que compartir su código con la misma licencia.

El instalador incluye `LICENCIAS.txt`, con las licencias de todas las bibliotecas que usa Zas. La lectura de JPEG se basa en parte en el trabajo del Independent JPEG Group.
