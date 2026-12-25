<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="arte/zas-animado-fondo-oscuro.svg">
  <img src="arte/zas-animado.svg" width="360" alt="Zas">
</picture>

**Double-click. Zas. There's your photo.**

A simple image viewer for Windows with one obsession: showing your photo *now*.

**[⬇ Download Zas 0.4.4 beta for Windows (.exe, 1 MB)](https://github.com/reiterstahl/zas/releases/download/v0.4.4-beta/Instalar-Zas-0.4.4.exe)**

[Portable version](https://github.com/reiterstahl/zas/releases/download/v0.4.4-beta/Zas-portable-0.4.4.zip) · [All versions](https://github.com/reiterstahl/zas/releases)

**English** · [Español](README.es.md)

</div>

![A photo growing from the double-click until it fills the screen](docs/img/apertura.png)

## The goal

**To build the fastest image viewer in the world.**

It is a goal, not a claim. We will only say it once a [public benchmark that anyone can repeat](docs/measuring.md) proves it. That tool is already part of this repository.

## Preliminary results

Milliseconds from launching the viewer until the photo is on screen. Lower is better.

| Viewer | 12 MP | 24 MP | 45 MP |
|---|---:|---:|---:|
| **Zas 0.4.3** | **57** | **68** | **71** |
| Zas, see-through background | 95 | 90 | 94 |
| Zas, with the opening effect | 105 | 110 | 106 |
| Honeyview 5.53 | 228 | 258 | 291 |
| IrfanView 4.73 | 226 | 265 | 339 |
| JPEGView 1.3.46 | 185 | 279 | 425 |
| QuickView 6.59.2.1 | 268 | 282 | 415 |
| qView 7.1 | 282 | 357 | 524 |
| nomacs 3.22.6 | 326 | 392 | 556 |
| ImageGlass 10.1.0.1221 | 437 | 427 | 438 |
| FastStone 8.5 | 331 | 435 | 462 |
| XnView MP 1.12.4 | 444 | 502 | 576 |
| Windows Photos 2608.1401.21.0 | 740 | 715 | 722 |

Measured on December 24, 2026, on one PC: Windows 11, Ryzen 9 9900X, GeForce RTX 4070 Ti SUPER, 3840×2160 at 240 Hz. Each number is the median of 10 openings of a JPEG already in the Windows file cache. [Every measurement](docs/resultados/2026-12-24-zas-0.4.3.csv) · [How we measure](docs/measuring.md)

**Read them with care:**

- It is a single, powerful PC and ten other viewers. There are more viewers out there, and more modest computers.
- With the opening effect, the clock stops when the photo is big enough to be recognized, while it is still growing. The effect takes about 0.2 seconds in all.
- Every program starts from scratch, including Windows Photos, which may open faster if Windows already has it in memory.
- That PC runs MacType and Windhawk, which load themselves into other programs, Zas included, and may add some time to them.
- We make Zas and we ran the test. The tool is included with the portable version, so you can check it on your own PC.

Earlier runs: [Zas 0.4.2](docs/resultados/2026-12-24-zas-0.4.2.csv) and [Zas 0.4.1](docs/resultados/2026-12-24-zas-0.4.1.csv). In the 0.4.1 run, ASUS GPU Tweak III was loading itself into every viewer and made all the times higher.

## The rule

**If it doesn't help you see the photo, it stays out.**

- Open, zoom, next, close. That's all.
- No editing, no catalog, no cloud, no accounts.
- No Internet connection of any kind: your photos never leave your computer.
- Nothing may delay the first image. Not even our own logo.

## Features

- **Gallery:** browse the folder with the arrow keys. Neighboring photos are loaded ahead of time.
- **Zoom:** scroll towards the cursor, drag to move around, double-click for actual size.
- **Formats:** JPEG, PNG, WebP, GIF, BMP, HEIC and AVIF. Animated GIF, WebP and PNG files play.
- **True colors:** embedded color profiles, such as the Display P3 of iPhone photos, are converted to sRGB.
- **Phone photos the right way up**, thanks to EXIF orientation.
- **Full screen or window:** drag the window from anywhere on the photo. Zas remembers the mode, position and size you used last.
- **Your background:** pick its color and how much of the desktop shows through.
- **Opening effect (optional):** the photo grows from the spot you double-clicked, animated by Windows at your monitor's refresh rate.
- **Small:** a program of about 2 MB with a 1 MB installer.

![Zas showing a photo in full screen, with its name and position in the folder](docs/img/galeria.jpg)

## Status

**Beta:** version 0.4.4. It is complete enough for everyday use and each release is tested on real Windows, but expect rough edges. Reports are welcome in [Issues](https://github.com/reiterstahl/zas/issues).

The viewer and the installer follow your Windows language: Spanish, or English for any other. You can also choose it from the menu.

## Install

Requires 64-bit Windows 10 or later.

1. Download `Instalar-Zas-0.4.4.exe` from [Releases](https://github.com/reiterstahl/zas/releases) and run it. It installs for your user only and does not ask for administrator rights.
2. Choose whether you want the opening effect.
3. On the last page, leave **Choose Zas as the default viewer** checked. Windows Settings opens so you can confirm it: Windows does not let any program do this on its own.

The installer is not code-signed, so Windows SmartScreen may show a warning. There is also a portable version, `Zas-portable-0.4.4.zip`: unzip it and drop a photo on `zas.exe`.

### HEIC and AVIF

Zas opens these with the decoders built into Windows. Windows 11 usually includes them; if one is missing, Zas tells you which to install from the Microsoft Store:

| Format | Extensions needed |
|---|---|
| HEIC | [HEIF Image Extension](https://apps.microsoft.com/detail/9pmmsr1cgpwg) (free) and [HEVC Video Extensions](https://apps.microsoft.com/detail/9nmzlz57r3t7) (paid) |
| AVIF | [HEIF Image Extension](https://apps.microsoft.com/detail/9pmmsr1cgpwg) and [AV1 Video Extension](https://apps.microsoft.com/detail/9mvzqvxjbq9v) (both free) |

Windows does not pass on the transparency of these two formats, so see-through areas look black.

## Controls

| Action | Keyboard | Mouse |
|---|---|---|
| Next / previous | <kbd>→</kbd> <kbd>←</kbd>, <kbd>Space</kbd> / <kbd>Backspace</kbd>, <kbd>PgDn</kbd> / <kbd>PgUp</kbd> | Side buttons |
| First / last | <kbd>Home</kbd> / <kbd>End</kbd> | |
| Zoom | <kbd>+</kbd> <kbd>-</kbd> | Wheel |
| Actual size / fit | <kbd>1</kbd> / <kbd>0</kbd> | Double-click toggles |
| Move around a zoomed photo | | Drag |
| Move the window | | Drag the photo when it is not zoomed, or the title bar |
| Rotate clockwise (the file is not changed) | <kbd>R</kbd> | |
| Full screen / window | <kbd>F</kbd> or <kbd>F11</kbd> | In full screen, click outside the photo |
| Opening effect on / off | <kbd>E</kbd> | |
| Open another image | <kbd>Ctrl</kbd>+<kbd>O</kbd> | Drop it on the window |
| Options menu | <kbd>Menu</kbd> or <kbd>Shift</kbd>+<kbd>F10</kbd> | Right-click |
| Close | <kbd>Esc</kbd> | |

## Options

Right-click anywhere on the photo. Changes apply immediately and are remembered.

| Option | Choices | Default |
|---|---|---|
| Background transparency | None, 20%, 40%, 60%, 80% | None |
| Background color | Zas ink, black, gray, white or any other | Zas ink |
| When opening a photo | Same as last time, always full screen, always in a window | Same as last time |
| Opening effect | On, off | Off |
| Language | Same as Windows, Spanish, English | Same as Windows |

The defaults are the fastest combination. Transparency and the opening effect add a few hundredths of a second.

## What makes it fast

1. **It never decodes more than it needs.** JPEG can be decoded straight to 1/2, 1/4 or 1/8 of its size, so Zas picks the smallest one that still covers the screen.
2. **It decodes a single JPEG on every core.** The format is one long sequence with no marks to jump to. Zas finds where each strip begins, in parallel, and decodes all strips at once. The result is identical, pixel by pixel, to decoding it in order.
3. **Everything starts at once.** The photo is already decoding while the window is being created.
4. **The first frame doesn't wait for the graphics card.** With the default options it is drawn with GDI. With transparency or the opening effect, it starts on WARP, the software renderer built into Windows, which is ready much sooner. The GPU gets ready with the photo already in view and then takes over.
5. **The next photo is already there.** Neighbors are decoded in the background, on threads that never hold up the current one.
6. **Libraries load only when used.** Direct3D, Direct2D and DirectWrite are not loaded at startup.

## How we test it

Being fast is worth nothing if a photo looks wrong or a damaged file closes the viewer. This is what version 1.0.0 went through:

| Test | What it checks | Result |
|---|---|---|
| Real photos | 110 JPEGs from real cameras and phones, compared with [Pillow](https://python-pillow.org), an independent decoder: size, orientation and colors | All 110 match |
| Random files | More than 7 million damaged or made-up files thrown at the decoders | Found a damaged PNG that could close Zas. Fixed, and it has not failed since |
| Parallel JPEG | Every strip decoded on several cores against the same photo decoded in order | Identical, pixel by pixel |
| Real Windows | Installs, opens, zooms, rotates, moves the window and uninstalls, like a person would, on Windows Server. HEIC, AVIF, color profiles and animations, also on Windows 11 | Passes |
| Flicker | Watches the screen during 36 openings, with every background and effect, and with a slow graphics card | No flicker |
| Speed | JPEG decoding against the previous version, with 12, 24 and 45 MP photos | Same speed as 0.4.4 |

The random-file test runs again every week. Everything is in this repository: see [Build](#build) to repeat it.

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
| [moxcms](https://github.com/awxkee/moxcms) | Color profiles |
| Windows Imaging Component | HEIC and AVIF |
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
tools/fuzz.sh 60              # feeds random files to the decoders for 60 seconds
```

Wine has no compositor, so the [Windows workflow](.github/workflows/windows.yml) checks the translucent background and the opening effect on real Windows, along with HEIC, AVIF, color profiles and animations. Run it from the Actions tab.

`tools/fotos/bajar.py` downloads photos from real cameras and phones from Wikimedia Commons, and `tools/fotos/comparar.py` checks that Zas shows them the same way Pillow does.

Wine timings say nothing about Windows. For real numbers, see [How we measure](docs/measuring.md).

## Roadmap

- [x] Prototype and benchmark tool
- [x] Gallery, zoom, formats and orientation
- [x] Installer and optional opening effect
- [x] Window mode, options menu and translucent background
- [x] Interface in English and Spanish
- [x] Faster decoding of large JPEGs
- [x] Animated images and color profiles
- [x] HEIC and AVIF
- [x] First published comparison, against ten other viewers
- [x] Tests with random files and with photos from real cameras and phones
- [ ] Repeat the comparison on more modest PCs
- [ ] macOS version

## License

Zas is free software under the [GPL-3.0](LICENSE): you can use, study, share and modify it. If you distribute your own version, you must share its source code under the same license.

The installer includes `LICENCIAS.txt`, with the licenses of every library Zas uses. JPEG support is based in part on the work of the Independent JPEG Group.
