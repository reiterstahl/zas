<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="arte/zas-animado-fondo-oscuro.svg">
  <img src="arte/zas-animado.svg" width="360" alt="Zas">
</picture>

**Double-click. Zas. There's your photo.**

A simple image viewer for Windows with one obsession: showing your photo *now*.

**English** · [Español](README.es.md)

</div>

![A photo growing from the double-click until it fills the screen](docs/img/apertura.png)

## The goal

**To build the fastest image viewer in the world.**

It is a goal, not a claim. We will only say it once a [public benchmark that anyone can repeat](docs/measuring.md) proves it. That tool is already part of this repository.

## The rule

**If it doesn't help you see the photo, it stays out.**

- Open, zoom, next, close. That's all.
- No editing, no catalog, no cloud, no accounts.
- No Internet connection of any kind: your photos never leave your computer.
- Nothing may delay the first image. Not even our own logo.

## Features

- **Gallery:** browse the folder with the arrow keys. Neighboring photos are loaded ahead of time.
- **Zoom:** scroll towards the cursor, drag to move around, double-click for actual size.
- **Formats:** JPEG, PNG, WebP, BMP and GIF (first frame).
- **Phone photos the right way up**, thanks to EXIF orientation.
- **Full screen or window:** drag the window from anywhere on the photo. Zas remembers the mode, position and size you used last.
- **Your background:** pick its color and how much of the desktop shows through.
- **Opening effect (optional):** the photo grows from the spot you double-clicked, animated by Windows at your monitor's refresh rate.
- **Small:** a 2 MB program with an installer under 1 MB.

![Zas showing a photo in full screen, with its name and position in the folder](docs/img/galeria.jpg)

## Status

Version 0.3.0, in active development. It works and is being tested on Windows. The viewer's interface is currently in Spanish; the installer follows your Windows language (English or Spanish).

## Install

Requires 64-bit Windows 10 or later.

1. Run `Instalar-Zas-0.3.0.exe`. It installs for your user only and does not ask for administrator rights.
2. Choose whether you want the opening effect.
3. On the last page, leave **Choose Zas as the default viewer** checked. Windows Settings opens so you can confirm it: Windows does not let any program do this on its own.

There are no public downloads yet; for now the installer has to be [built from source](#build). It is not code-signed, so Windows SmartScreen may show a warning.

## Controls

| Action | Keyboard | Mouse |
|---|---|---|
| Next / previous | <kbd>→</kbd> <kbd>←</kbd>, <kbd>Space</kbd> / <kbd>Backspace</kbd>, <kbd>PgDn</kbd> / <kbd>PgUp</kbd> | Side buttons |
| First / last | <kbd>Home</kbd> / <kbd>End</kbd> | |
| Zoom | <kbd>+</kbd> <kbd>-</kbd> | Wheel |
| Actual size / fit | <kbd>1</kbd> / <kbd>0</kbd> | Double-click toggles |
| Move around a zoomed photo | | Drag |
| Move the window | | Drag the photo when it is not zoomed, or the title bar |
| Full screen / window | <kbd>F</kbd> or <kbd>F11</kbd> | |
| Opening effect on / off | <kbd>E</kbd> | |
| Open another image | <kbd>Ctrl</kbd>+<kbd>O</kbd> | Drop it on the window |
| Options menu | <kbd>Menu</kbd> or <kbd>Shift</kbd>+<kbd>F10</kbd> | Right-click |
| Close | <kbd>Esc</kbd> | |

## Options

Right-click anywhere on the photo. Changes apply immediately and are remembered.

| Option | Choices | Default |
|---|---|---|
| Background transparency | None, 20 %, 40 %, 60 %, 80 % | None |
| Background color | Zas ink, black, gray, white or any other | Zas ink |
| When opening a photo | Same as last time, always full screen, always in a window | Same as last time |
| Opening effect | On, off | Off |

The defaults are the fastest combination: transparency and the opening effect have to wait for the graphics card before showing the photo.

## What makes it fast

1. **It never decodes more than it needs.** JPEG can be decoded straight to 1/2, 1/4 or 1/8 of its size, so Zas picks the smallest one that still covers the screen.
2. **Everything starts at once.** The photo is already decoding while the window is being created.
3. **The first frame doesn't wait for the graphics card.** With the default options it is drawn with GDI; the GPU gets ready with the photo already in view and then takes over zooming and panning.
4. **The next photo is already there.** Neighbors are decoded in the background, on threads that never hold up the current one.
5. **Libraries load only when used.** Direct3D, Direct2D and DirectWrite are not loaded at startup.

## Technology

| Technology | What it does here |
|---|---|
| [Rust](https://www.rust-lang.org) | The whole program, compiled to native code with no runtime or UI framework |
| [windows-rs](https://github.com/microsoft/windows-rs) | Direct access to the Windows API |
| Win32 and GDI | Window, input, menu and first frame |
| Direct3D 11, Direct2D and DirectWrite | Zoom, panning, text and the animated logo |
| DirectComposition | Translucent background and opening effect |
| [libjpeg-turbo](https://libjpeg-turbo.org) | JPEG decoding with SIMD instructions |
| [image](https://github.com/image-rs/image) | PNG, WebP, GIF and BMP |
| [NSIS](https://nsis.sourceforge.io) | Installer |
| Docker, MinGW-w64 and Wine | Building and testing for Windows from Linux |

## Project layout

| Folder | Contents |
|---|---|
| `crates/nucleo` | Core: decoding, scaling, gallery and zoom. Independent of the operating system, ready for a future Mac version |
| `crates/zas` | The Windows viewer |
| `crates/medidor` | The benchmark tool |
| `instalador` | Installer script |
| `arte` | Logo, icon and animation |
| `tools` | Build and test scripts |

The code and its comments are written in Spanish.

## Build

You only need Linux and Docker:

```bash
tools/compilar.sh --pruebas   # tests, lints and builds; leaves everything in dist/
tools/probar-wine.sh          # uses the viewer and installer under Wine, saves screenshots
```

Wine has no compositor, so the [Windows workflow](.github/workflows/windows.yml) checks the translucent background and the opening effect on real Windows. Run it from the Actions tab.

Wine timings say nothing about Windows. For real numbers, see [How we measure](docs/measuring.md).

## Roadmap

- [x] Prototype and benchmark tool
- [x] Gallery, zoom, formats and orientation
- [x] Installer and optional opening effect
- [x] Window mode, options menu and translucent background
- [ ] Faster decoding of large JPEGs
- [ ] Animated GIFs and color profiles
- [ ] HEIC and AVIF
- [ ] Published comparison against other viewers
- [ ] macOS

## License

Zas is free software under the [GPL-3.0](LICENSE): you can use, study, share and modify it. If you distribute your own version, you must share its source code under the same license.

The installer includes `LICENCIAS.txt`, with the licenses of every library Zas uses. JPEG support is based in part on the work of the Independent JPEG Group.
