# Zas en la Microsoft Store

Se llama **Zas Image Viewer**, porque «Zas» a secas no está disponible en la Store. Una vez instalado, en Windows aparece como «Zas». El paquete lleva el mismo `zas.exe` que el instalador, que se da cuenta de que vino de la Store y cambia solo esto:

| | Con el instalador | Con la Store |
|---|---|---|
| Ver si hay una nueva | Abre la página de versiones en el navegador | Abre las actualizaciones de la Store |
| Opciones | `HKCU\Software\Zas` | Las mismas, pero adentro del paquete. Windows las borra al desinstalar |
| Efecto de apertura | Se elige al instalar, o con la tecla E | Con la tecla E o desde el menú |

## Decisiones

- **Un solo permiso especial, `runFullTrust`.** Lo necesita cualquier programa de Windows clásico, y Zas recorre la carpeta de la foto que abrís. No se pide `unvirtualizedResources`: con Pidi ahorraba entre 10 y 30 ms, pero Microsoft tiene que aprobarlo aparte y las opciones quedarían en el equipo después de desinstalarlo.
- **Se registra para las mismas 13 extensiones que el instalador.** Una prueba del núcleo lo comprueba.
- **Quien ya usaba Zas conserva sus opciones.** El paquete puede leer las del instalador, pero no cambiarlas. Si quedan los dos, conviene desinstalar el otro para no ver dos «Zas» en «Abrir con».
- **El paquete se sube sin firmar.** Lo firma Microsoft al aprobarlo. Esa firma no sirve para el instalador de GitHub.

## Armarlo

El trabajo [Tienda](../.github/workflows/tienda.yml) corre con cada PR que toque el paquete, o a mano desde GitHub:

1. Compila igual que para una versión.
2. Arma el paquete y le pasa la revisión previa de Microsoft (Windows App Certification Kit).
3. Lo instala en un Windows descartable, abre fotos con doble clic y lo desinstala.
4. Mide cuánto tarda en abrir con doble clic, contra el mismo Zas sin paquete.
5. Hace las capturas de la ficha: `es-1` a `es-4` y `en-1` a `en-4`, con los paisajes que dibuja [paisajes.py](../tools/paisajes.py).

El paquete queda en el artefacto `paquete-para-la-tienda`, y las capturas, en `capturas`. Los logos los dibuja [logos-tienda.py](../tools/logos-tienda.py).

El 30 de diciembre de 2026, en dos equipos de GitHub y con 30 aperturas de la foto de 24 MP por caso, el paquete tardó 54 y 62 ms más: una mediana de 140 y 141 ms, contra 86 y 80. Con Pidi había dado algo parecido, entre 25 y 64 ms. Es lo que suma Windows al abrir una app de un paquete.

Esos equipos son máquinas virtuales, y ahí cuesta más. El 31 de diciembre, en una PC real con Windows 11 y pantallas 4K, 15 aperturas por turnos de cada una con la foto de 24 MP dieron 66 ms contra 44 en un monitor de 240 Hz, y 59 contra 40 en uno de 119 Hz. Se cuenta desde que se pide abrir hasta que Zas destapa la foto.

## Subirlo la primera vez

1. En Partner Center, reservar el nombre.
2. En **Product identity**, copiar los tres datos a [identidad.json](../tienda/identidad.json): `Package/Identity/Name` en `nombre`, `Package/Identity/Publisher` en `editor` y `Package/Properties/PublisherDisplayName` en `autor`. No son secretos: van adentro de cualquier paquete. Ya están: el nombre quedó reservado el 30 de diciembre de 2026.
3. Correr el trabajo **Tienda** y bajar `paquete-para-la-tienda`.
4. Llenar la ficha de una vez: en Partner Center, **Export listing**. Con ese CSV y las capturas, `python3 tools/ficha-tienda.py exportado.csv capturas zas-ficha` arma una carpeta con los textos en [español](../tienda/ficha/es.md) y en [inglés](../tienda/ficha/en.md). Se carga con **Import listings › Import folder**.
5. Completar el resto del envío con lo de abajo.

Si al subir el paquete Partner Center no acepta «Zas» como nombre dentro de Windows, se cambia `menu` por `Zas Image Viewer` en [identidad.json](../tienda/identidad.json) y se arma de nuevo.

| Dónde | Qué poner |
|---|---|
| Precio | Gratis, en todos los mercados |
| Categoría | Photo & video |
| Política de privacidad | `https://github.com/reiterstahl/zas#privacy` |
| Sitio web | `https://zas.centeran.com/` |
| Contacto de soporte | `https://github.com/reiterstahl/zas/issues` |
| ¿Accede a información personal? | No |
| Clasificación por edades | Es una utilidad: sin violencia, compras, chat ni contenido de otras personas |

### Por qué usa `runFullTrust`

> Zas is a native Win32 desktop application written in Rust. runFullTrust is required to run its Win32 process and to read the image the user opens and the other images in the same folder, so the arrow keys can move through them. It never modifies image files, never connects to the internet, never asks for elevation, and installs no services or drivers.

### Notas para quien lo certifica

> 1. Open Zas from the Start menu and click its window to choose an image, or right-click any image and choose Open with › Zas.
> 2. The left and right arrow keys move through the images in the same folder. The mouse wheel zooms.
> 3. F switches between full screen and window. Right-click shows every option. Esc closes Zas.
>
> HEIC and AVIF need Microsoft's HEIF, HEVC and AV1 extensions from the Store. If one is missing, Zas says which one to install.
>
> No account is needed. Source code: https://github.com/reiterstahl/zas

## Después

Se publicó por primera vez el 31 de diciembre de 2026, con la 1.7.0: [Zas Image Viewer](https://apps.microsoft.com/detail/9NP0B3XFZH30).

Cada versión nueva:

1. Subir el número en `Cargo.toml`. La Store no acepta dos veces el mismo.
2. Escribir las novedades en [es.md](../tienda/ficha/es.md) y [en.md](../tienda/ficha/en.md).
3. Correr **Tienda** y, cuando pase todo, [Subir a la tienda](../.github/workflows/subir-tienda.yml) con el número de esa corrida.

**Subir a la tienda** se lanza a mano, solo desde `main`, y tiene tres modos:

| Modo | Qué hace |
|---|---|
| `comprobar` | Muestra el envío actual. No cambia nada |
| `borrador` | Deja en Partner Center el envío con el paquete y los textos nuevos, sin mandarlo |
| `enviar` | Hace lo mismo y lo manda a certificar. Cuando Microsoft lo aprueba, se publica |

Usa la [herramienta de Microsoft](https://learn.microsoft.com/en-us/windows/apps/publish/msstore-dev-cli/github-actions), que copia el envío anterior: precio, edades y capturas quedan igual. Si ya había un borrador, lo reemplaza. Un borrador que creó la herramienta no conviene tocarlo en Partner Center, porque después ella no puede mandarlo.

No usa ninguna clave. Microsoft confía en lo que GitHub firma para el entorno `tienda` de este repositorio, que solo puede usar `main`. Eso se configura una vez en Entra, en la aplicación **Zas GitHub**, en **Certificates & secrets › Federated credentials**: emisor `https://token.actions.githubusercontent.com` y sujeto `repo:reiterstahl@73201877/zas@1510437333:environment:tienda`. En el entorno están los tres números que dicen a qué cuenta entrar: `AZURE_AD_TENANT_ID`, `AZURE_AD_APPLICATION_CLIENT_ID` y `SELLER_ID`.
