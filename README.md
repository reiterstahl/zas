<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="arte/zas-animado-fondo-oscuro.svg">
  <img src="arte/zas-animado.svg" width="360" alt="Zas">
</picture>

**Double-click. Zas. There's your photo.**

A simple image viewer for Windows, Mac and Linux with one obsession: showing your photo *now*.

[![Rust](https://img.shields.io/badge/Rust-2024-FF4F2E?style=flat-square&labelColor=343840&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Windows 10 or later](https://img.shields.io/badge/Windows-10%20%7C%2011-FF4F2E?style=flat-square&labelColor=343840)](https://github.com/reiterstahl/zas/releases/latest)
[![macOS 12 or later, beta](https://img.shields.io/badge/macOS-12%2B%20beta-FF4F2E?style=flat-square&labelColor=343840&logo=apple&logoColor=white)](https://github.com/reiterstahl/zas/releases)
[![Linux, beta](https://img.shields.io/badge/Linux-beta-FF4F2E?style=flat-square&labelColor=343840&logo=linux&logoColor=white)](https://github.com/reiterstahl/zas/releases)
[![Direct3D 11](https://img.shields.io/badge/Graphics-Direct3D%2011-FF4F2E?style=flat-square&labelColor=343840)](https://learn.microsoft.com/windows/win32/direct3d11/atoc-dx-graphics-direct3d-11)
[![Latest release](https://img.shields.io/github/v/release/reiterstahl/zas?style=flat-square&label=Release&color=FF4F2E&labelColor=343840)](https://github.com/reiterstahl/zas/releases/latest)
[![License GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-FF4F2E?style=flat-square&labelColor=343840)](LICENSE)

Sibling of **[Pidi](https://github.com/reiterstahl/pidi)**, the PDF reader, and **[Mausi](https://github.com/reiterstahl/mausi)**, which keeps the cursor at the same height between monitors.

**[⬇ Download Zas 1.9.0 for Windows (.exe, 2.3 MB)](https://github.com/reiterstahl/zas/releases/download/v1.9.0/Instalar-Zas-1.9.0.exe)**

**[zas.centeran.com](https://zas.centeran.com/)** · [For Mac (beta)](https://github.com/reiterstahl/zas/releases/tag/v1.9.0-mac-beta) · [For Linux (beta)](https://github.com/reiterstahl/zas/releases/tag/v1.9.0-linux-beta) · [Portable version](https://github.com/reiterstahl/zas/releases/download/v1.9.0/Zas-portable-1.9.0.zip) · [All versions](https://github.com/reiterstahl/zas/releases)

**English** · [Español](README.es.md)

</div>

![A photo growing from the double-click until it fills the screen](docs/img/apertura.png)

## Website

**[zas.centeran.com](https://zas.centeran.com/)** tells the story as you scroll: the race against ten other viewers, how a photo gets decoded in strips, and the damaged files Zas has to survive. It is available in English and Spanish.

[![Zas website: zas.centeran.com](docs/img/sitio-en.jpg)](https://zas.centeran.com/)

## The goal

**To build the fastest image viewer in the world.**

It is a goal, not a claim. We will only say it once a [public benchmark that anyone can repeat](docs/measuring.md) proves it. That tool is already part of this repository.

## Results

Milliseconds from launching the viewer until the photo is on screen. Lower is better.

**Desktop:** Ryzen 9 9900X, GeForce RTX 4070 Ti SUPER, 3840×2160 at 240 Hz

| Viewer | 12 MP | 24 MP | 45 MP | 12 MP, upright phone |
|---|---:|---:|---:|---:|
| **Zas 1.3.1** | **41** | **43** | **45** | **38** |
| Zas 1.3.1, see-through background | 89 | 89 | 87 | 84 |
| Zas 1.3.1, with the opening effect | 92 | 92 | 91 | 88 |
| IrfanView 4.73 | 177 | 214 | 290 | 202 |
| Honeyview 5.53 | 224 | 259 | 293 | 231 |
| JPEGView 1.4.06 | 181 | 276 | 418 | 177 |
| QuickView 6.59.2.1 | 299 | 302 | 430 | 285 |
| qView 7.1 | 258 | 317 | 444 | 262 |
| nomacs 3.22.6 | 268 | 329 | 453 | 272 |
| FastStone 8.5 | 278 | 390 | 408 | 307 |
| XnView MP 1.12.4 | 382 | 424 | 500 | 400 |
| ImageGlass 10.1.0.1221 | 496 | 446 | 527 | 471 |
| Windows Photos 2608.1401.21.0 | 734 | 737 | 717 | 740 |

**2020 laptop:** Core i7-10875H, GeForce RTX 2060 Max-Q, 3840×2400 at 60 Hz, plugged in

| Viewer | 12 MP | 24 MP | 45 MP |
|---|---:|---:|---:|
| **Zas 1.0.0** | **118** | **147** | **151** |
| Zas 1.0.0, see-through background | 123 | 151 | 155 |
| Zas 1.0.0, with the opening effect | 223 | 212 | 226 |
| JPEGView 1.4.06 | 194 | 332 | 471 |
| QuickView 6.59.2.1 | 228 | 370 | 435 |
| Honeyview 5.53 | 337 | 419 | 582 |
| IrfanView 4.73 | 325 | 469 | 634 |
| XnView MP 1.12.4 | 440 | 516 | 672 |
| nomacs 3.22.6 | 508 | 658 | 922 |
| qView 7.1 | 522 | 661 | 998 |
| ImageGlass 10.1.0.1221 | 694 | 687 | 692 |
| FastStone 8.5 | 499 | 743 | 728 |
| Windows Photos 2608.1401.21.0 | 1066 | 1059 | 1058 |

**Entry-level laptop:** Core i3-4030U from 2014 with two cores, 8 GB of memory, 1366×768 at 60 Hz, plugged in

| Viewer | 12 MP | 24 MP | 45 MP | 12 MP, upright phone |
|---|---:|---:|---:|---:|
| **Zas 1.3.0** | **139** | **188** | **337** | **128** |
| Zas 1.3.0, see-through background | 154 | 227 | 379 | 150 |
| Zas 1.3.0, with the opening effect | 194 | 246 | 339 | 170 |
| QuickView 6.59.2.1 | 279 | 595 | 553 | 278 |
| JPEGView 1.4.06 | 366 | 595 | 1034 | 367 |
| FastStone 8.5 | 615 | 724 | 1147 | 696 |
| XnView MP 1.12.4 | 638 | 762 | 1100 | 868 |
| Honeyview 5.53 | 586 | 804 | 954 | 601 |
| ImageGlass 10.1.0.1221 | 923 | 948 | 877 | 868 |
| qView 7.1 | 651 | 1009 | 1542 | 693 |
| nomacs 3.22.6 | 780 | 1073 | 1634 | 826 |
| Windows Photos 2026.11120.10001.0 | 1498 | 1507 | 1566 | 1528 |
| ImageGlass 8.7.10.26 | 3114 | 3924 | 5190 | 3346 |

The first two run Windows 11, and the third one Windows 10. The 2020 laptop was measured on December 25, 2026, the entry-level one on the 26th, and the desktop on the 27th. Each number is the median of 10 to 60 openings of a JPEG already in the Windows file cache; the first opening of each viewer is left out. None of the 6,989 openings failed, counting the ones below.

### Other formats

The desktop again, on December 26, with three versions of Zas taking turns and the default options:

| Photo | Zas 1.0.0 | Zas 1.2.0 | Zas 1.3.0 |
|---|---:|---:|---:|
| JPEG from an upright phone, 12 MP | 63 | 50 | **40** |
| Progressive JPEG, 12 MP | 145 | 58 | **58** |
| Progressive JPEG, 24 MP | 235 | 85 | **84** |
| Progressive JPEG, 45 MP | 390 | 132 | **131** |
| PNG, 12 MP | 106 | 84 | **80** |
| PNG, 24 MP | 173 | 136 | **133** |
| WebP, 12 MP | 279 | 149 | **149** |
| WebP, 24 MP | 536 | 273 | **263** |

1.3.1 takes the same time as 1.3.0: taking turns on the 27th with the 24 MP photos, it needed 85 ms for the progressive JPEG, 135 for the PNG and 271 for the WebP, against 86, 134 and 271.

The same on the entry-level laptop, median of 14 openings:

| Photo | Zas 1.0.0 | Zas 1.2.0 | Zas 1.3.0 |
|---|---:|---:|---:|
| JPEG from an upright phone, 12 MP | 160 | 145 | **125** |
| Progressive JPEG, 12 MP | 494 | 255 | **256** |
| PNG, 12 MP | 471 | 329 | **276** |
| WebP, 12 MP | 1322 | 620 | **475** |
| JPEG, 45 MP | 350 | 314 | **318** |

And SVG, on the desktop on December 28, with version 1.4.0:

| Drawing | Until it is on screen |
|---|---:|
| Four squares | 42 |
| Four squares and one word | 48 |
| [Tiger](https://commons.wikimedia.org/wiki/File:Ghostscript_Tiger.svg), 69 KB | 44 |
| World map, 1.1 MB | 60 |
| Periodic table, with 975 pieces of text | 79 |

These are timed by Zas itself, not by the benchmark tool: median of 11 or 15 openings. Text needs the list of installed fonts, and this PC has more than a thousand: the first drawing with text after turning it on may take one to three seconds.

The other viewers have not been measured with these formats yet.

Every measurement: Zas 1.4.0 on the desktop, against [1.3.1 and 1.3.4](docs/resultados/2026-12-28-zas-1.4.0-ryzen-9900x-versiones.csv), [repeated](docs/resultados/2026-12-28-zas-1.4.0-ryzen-9900x-repeticion.csv) and with [SVG](docs/resultados/2026-12-28-zas-1.4.0-ryzen-9900x-svg.csv) · Zas 1.3.1 on the desktop, against [the other viewers](docs/resultados/2026-12-27-zas-1.3.1-ryzen-9900x.csv), against [Windows Photos](docs/resultados/2026-12-27-zas-1.3.1-ryzen-9900x-fotos.csv), against [1.2.0 and 1.3.0](docs/resultados/2026-12-27-zas-1.3.1-ryzen-9900x-versiones.csv) and with [other formats](docs/resultados/2026-12-27-zas-1.3.1-ryzen-9900x-formatos.csv) · All viewers: [2020 laptop](docs/resultados/2026-12-25-zas-1.0.0-i7-10875h.csv) and [entry-level laptop](docs/resultados/2026-12-26-zas-1.3.0-i3-4030u.csv) · Versions of Zas on the entry-level laptop: [default options](docs/resultados/2026-12-26-zas-1.3.0-i3-4030u-versiones.csv) · Final image and memory: [desktop](docs/resultados/2026-12-25-zas-1.0.0-ryzen-9900x-detalle.csv) · [laptop](docs/resultados/2026-12-25-zas-1.0.0-i7-10875h-detalle.csv) · [How we measure](docs/measuring.md)

**Read them with care:**

- They are three PCs and eleven other viewers, ten on each. There are more viewers out there, and many other computers.
- On the desktop, everything was measured the same morning, in three back-to-back runs. The numbers for Zas with the default options gather its 60 openings per photo; in the run with the other viewers alone, it took 38, 43, 45 and 38 ms. Windows Photos was measured separately a few minutes later, taking turns with Zas.
- 1.2.0, 1.3.0 and 1.3.1 take the same time there: 43 ms each with the 24 MP photo, taking turns. The afternoon before, with a virtual machine open, 1.2.0 and 1.3.0 had taken 48.
- 1.4.0 takes the same time as 1.3.1. On the 28th, taking turns with the 24 MP photo, 1.3.1 took 43 ms and 1.3.4 and 1.4.0 took 42. The table keeps the numbers of the 27th, the day the other viewers were measured. In the first of those two runs, 1.4.0 was still a test build that read the fonts for SVG more slowly; the rest was the same.
- On the 2020 laptop, no version after 1.0.0 has been measured yet.
- The fastest opening of 1.4.0 took 30 ms, with the upright 12 MP photo on the desktop. The tables show the median, which is what to expect.
- The opening effect has a cost: on the 2020 laptop, JPEGView shows the 12 MP photo sooner than Zas with the effect on.
- With the opening effect, the clock stops when the photo is big enough to be recognized, while it is still growing. The effect finishes about 0.3 seconds after launch on the desktop and 0.4 on the 2020 laptop.
- Zas is not the lightest on memory: 1.0.0 peaks at 190 to 330 MB with these photos. Honeyview stays at 40 MB or less.
- Every program starts from scratch, including Windows Photos, which may open faster if Windows already has it in memory.
- The desktop runs MacType and Windhawk, which load themselves into other programs, Zas included, and may add some time to them.
- The 2020 laptop also had ImageGlass 9.5 installed. It was slower than 10.1, so the table shows 10.1; both are in the file.
- We make Zas and we ran the test. The tool is included with the portable version, so you can check it on your own PC.

Earlier runs, on the desktop: Zas 1.3.0 with [default options](docs/resultados/2026-12-26-zas-1.3.0-ryzen-9900x.csv), [repeated](docs/resultados/2026-12-26-zas-1.3.0-ryzen-9900x-repeticion.csv) and [opening effect](docs/resultados/2026-12-26-zas-1.3.0-ryzen-9900x-efecto.csv), [Zas 1.0.0 against the other viewers](docs/resultados/2026-12-25-zas-1.0.0-ryzen-9900x.csv), Zas 1.2.0 with [default options](docs/resultados/2026-12-26-zas-1.2.0-ryzen-9900x.csv) and [opening effect](docs/resultados/2026-12-26-zas-1.2.0-ryzen-9900x-efecto.csv), [Zas 0.4.3](docs/resultados/2026-12-24-zas-0.4.3.csv), [Zas 0.4.2](docs/resultados/2026-12-24-zas-0.4.2.csv) and [Zas 0.4.1](docs/resultados/2026-12-24-zas-0.4.1.csv). In the 0.4.1 run, ASUS GPU Tweak III was loading itself into every viewer and made all the times higher.

## The rule

**If it doesn't help you see the photo, it stays out.**

- Open, zoom, next, close. That's all.
- No editing, no catalog, no cloud, no accounts.
- No Internet connection of any kind: your photos never leave your computer.
- Nothing may delay the first image. Not even our own logo.

## Features

- **Gallery:** browse the folder with the arrow keys. Neighboring photos are loaded ahead of time.
- **Zoom:** scroll towards the cursor, drag to move around, double-click for actual size.
- **Formats:** JPEG, PNG, WebP, GIF, BMP, HEIC, AVIF and SVG. Animated GIF, WebP, PNG and SVG files play, and you choose from the menu whether they repeat.
- **SVG drawn for your screen**, text included, and sharp up to 8192 pixels when you zoom in. Zas never opens other files or websites that a drawing points to, and does not run its scripts.
- **Copy and paste:** <kbd>Ctrl</kbd>+<kbd>C</kbd>, or <kbd>⌘</kbd>+<kbd>C</kbd> on Mac, copies the whole image, at full size and rotated the way you see it, to paste it into another program. Transparent parts stay transparent where the other program supports it, and turn white where it does not. You can still paste after closing Zas.
- **True colors:** embedded color profiles, such as the Display P3 of iPhone photos, are converted to sRGB.
- **Phone photos the right way up**, thanks to EXIF orientation.
- **Full screen or window:** drag the window from anywhere on the photo. Zas remembers the mode, position and size you used last.
- **Your background:** pick its color and how much of the desktop shows through.
- **Opening effect (optional):** the photo grows from the spot you double-clicked. On Windows, the system itself animates it at your monitor's refresh rate.
- **Your version at hand:** the last line of the right-click menu shows it, and opens a page in your browser that says whether there is a newer one. Zas itself never goes online.
- **Small:** a program of about 6 MB with a 2.3 MB installer.

![Zas showing a photo in full screen, with its name and position in the folder](docs/img/galeria.jpg)

## Status

**Stable:** version 1.9.0 for Windows. Mac and Linux have betas. Each release is tested on real Windows before it is published. If something does not work as it should, reports are welcome in [Issues](https://github.com/reiterstahl/zas/issues). If it is a security problem, please [report it in private](SECURITY.md).

The viewer and the installer follow your Windows language: Spanish, or English for any other. You can also choose it from the menu.

## Install

Requires 64-bit Windows 10 or later.

1. Download `Instalar-Zas-1.9.0.exe` from [Releases](https://github.com/reiterstahl/zas/releases) and run it. It installs for your user only and does not ask for administrator rights.
2. Choose whether you want the opening effect.
3. On the last page, leave **Choose Zas as the default viewer** checked. Windows Settings opens so you can confirm it: Windows does not let any program do this on its own.

It is also on the [Microsoft Store](https://apps.microsoft.com/detail/9NP0B3XFZH30), as **Zas Image Viewer**: it installs without warnings and updates itself. With the installer, photos open a little faster: on a Windows 11 PC, with a 24 MP photo in 4K, the Store version took about 20 ms longer per opening (66 ms against 44).

With [winget](https://learn.microsoft.com/windows/package-manager/winget/): `winget install Centeran.Zas`. It may be a few versions behind.

The installer is not code-signed, so Windows SmartScreen may show a warning. There is also a portable version, `Zas-portable-1.9.0.zip`: unzip it and drop a photo on `zas.exe`.

### Mac (beta)

For macOS 12 or later, on Apple Silicon or Intel. Download `Zas-1.9.0-mac.dmg` from [the beta's page](https://github.com/reiterstahl/zas/releases/tag/v1.9.0-mac-beta) and drag Zas onto Applications. The beta has no Apple signature, so macOS blocks it the first time: the file `Leeme - Read me.txt`, inside the download, explains how to open it.

It has been tested on macOS 15 and 26, on GitHub's machines. The background options and the opening effect are not on Mac yet.

### Linux (beta)

For 64-bit (x86-64) distributions with glibc 2.28 or later, on Wayland and X11. From [the beta's page](https://github.com/reiterstahl/zas/releases/tag/v1.9.0-linux-beta):

- **Debian, Ubuntu and derivatives:** download `zas_1.9.0_amd64.deb` and install it with `sudo apt install ./zas_1.9.0_amd64.deb`.
- **Any other:** download `Zas-linux-1.9.0-x86_64.tar.gz`, extract it wherever you like and open `bin/zas`.

It has been tested on Zorin OS 18 with GNOME, in a virtual machine, and on virtual screens with KDE Plasma, GNOME 48, Openbox, Sway and Weston, with KDE and GNOME at scales from 100% to 200%. It has not been tried yet on a physical PC with Linux.

On Wayland, the translucent background shows only in a window: in full screen, the system puts black behind it. On X11 it also shows in full screen, if the desktop blends its windows, as GNOME and KDE do.

#### HEIC and AVIF on Linux

Zas opens these with your distribution's libheif. The `.deb` usually installs it for you; if something is missing, Zas tells you which package to install. Fedora does not include the HEIC decoder: it comes in `libheif-freeworld`, from [RPM Fusion](https://rpmfusion.org).

### HEIC and AVIF on Windows

Zas opens these with the decoders built into Windows. Windows 11 usually includes them; if one is missing, Zas tells you which to install from the Microsoft Store:

| Format | Extensions needed |
|---|---|
| HEIC | [HEIF Image Extension](https://apps.microsoft.com/detail/9pmmsr1cgpwg) (free) and [HEVC Video Extensions](https://apps.microsoft.com/detail/9nmzlz57r3t7) (paid) |
| AVIF | [HEIF Image Extension](https://apps.microsoft.com/detail/9pmmsr1cgpwg) and [AV1 Video Extension](https://apps.microsoft.com/detail/9mvzqvxjbq9v) (both free) |

Windows does not pass on the transparency of these two formats, so see-through areas look black.

## Privacy

Zas does not collect or send any data. It never connects to the Internet, does not ask for administrator rights and does not change your images. It only reads the image you open and the others in its folder. The only thing it saves is your options; on Windows, uninstalling removes them. The menu can open a page in your browser, and only when you click it.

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
| Copy the image | <kbd>Ctrl</kbd>+<kbd>C</kbd> | Options menu |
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
| Repeat the animation | On, off. Shown only if the image moves | GIF, WebP and PNG repeat; each SVG does what it says |
| Opening effect | On, off | Off |
| Prepare the first photo | On, off. Windows only, and not shown in the Microsoft Store version | Off |
| Language | Same as Windows, Spanish, English | Same as Windows |

Transparency and the opening effect add a few hundredths of a second.

**Prepare the first photo.** Microsoft Defender checks all of Zas before letting it start, and does it again after a restart and whenever it updates. The next photo pays for that wait. With this option, a Windows task runs Zas for an instant when you sign in and when Defender finishes starting or updating. It shows nothing and does not stay in memory. On a virtual machine with Windows 11, the first photo after each of three restarts took 73 to 75 ms, against 182 to 268 without preparing. Turning the option off removes the task, and so does uninstalling. If you use the portable version, turn it off before deleting the folder.

## What makes it fast

1. **It never decodes more than it needs.** JPEG can be decoded straight to 1/2, 1/4 or 1/8 of its size, so Zas picks the smallest one that still covers the screen.
2. **It decodes a single JPEG on every core.** The format is one long sequence with no marks to jump to. Zas finds where each strip begins, in parallel, and decodes all strips at once. The result is identical, pixel by pixel, to decoding it in order. Progressive JPEGs store the photo in about ten passes; Zas decodes them all at the same time, each one a few rows behind the one it needs.
3. **Everything starts at once.** The photo is already decoding while the window is being created.
4. **The first frame doesn't wait for the graphics card.** With the default options it is drawn with GDI. With transparency or the opening effect, it starts on WARP, the software renderer built into Windows, which is ready much sooner. The GPU gets ready with the photo already in view and then takes over.
5. **The first photo comes first.** The graphics card and the neighboring photos wait until it is on screen, so a heavy photo gets the whole processor. After that, neighbors are decoded in the background, so the next one is already there.
6. **Libraries load only when used.** Direct3D, Direct2D and DirectWrite are not loaded at startup.

## How we test it

Being fast is worth nothing if a photo looks wrong or a damaged file closes the viewer. This is what Zas has gone through, up to version 1.9.0:

| Test | What it checks | Result |
|---|---|---|
| Real photos | 129 JPEGs from real cameras and phones, compared with [Pillow](https://python-pillow.org), an independent decoder: size, orientation and colors | All 129 match |
| Random files | More than 27 million damaged or made-up files thrown at the decoders | Found a damaged PNG that could close Zas. Fixed, and it has not failed since |
| Malicious SVG | 21 small drawings made to use up the memory or never finish, and others that point to outside files | All rejected or drawn in a fraction of a second, and nothing outside is opened |
| Parallel JPEG | Every strip and every progressive pass decoded on several cores, against the same photo decoded in order | Identical, pixel by pixel |
| Real Windows | Installs, opens, zooms, rotates, moves the window and uninstalls, like a person would, on Windows Server. HEIC, AVIF, color profiles and animations, also on Windows 11 | Passes |
| Flicker | Watches the screen during 48 openings, with every background and effect, and with a slow graphics card | No flicker |
| Planted libraries | Leaves copies of 26 Windows libraries next to the program, to see whether Zas loads any instead of the system ones | None |
| Speed | 1.9.0 against 1.8.0, on GitHub virtual machines, from launch to photo on screen | About the same, with and without the opening effect |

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
| [resvg](https://github.com/linebender/resvg) | SVG. Zas works out the animations |
| [moxcms](https://github.com/awxkee/moxcms) | Color profiles |
| Windows Imaging Component | HEIC and AVIF on Windows |
| [libheif](https://github.com/strukturag/libheif) | HEIC and AVIF on Linux, the one that comes with the system |
| [NSIS](https://nsis.sourceforge.io) | Installer |
| [wayland-rs](https://github.com/Smithay/wayland-rs) and [x11rb](https://github.com/psychon/x11rb) | Window, keyboard and mouse on Linux, without GTK or Qt |
| Docker, MinGW-w64 and Wine | Building and testing for Windows from Linux |

## Project layout

| Folder | Contents |
|---|---|
| `crates/nucleo` | Core: decoding, scaling, gallery and zoom. Independent of the operating system, shared by Windows, Mac and Linux |
| `crates/zas` | The Windows viewer |
| `crates/mac` | The viewer for Mac |
| `crates/linux` | The viewer for Linux |
| `crates/medidor` | The benchmark tool |
| `instalador` | Installer script |
| `arte` | Logo, icon and animation |
| `tienda` | [The Microsoft Store package](docs/tienda.md) (in Spanish) |
| `tools` | Build and test scripts |

The code and its comments are written in Spanish.

## Build

You only need Linux and Docker:

```bash
tools/compilar.sh --pruebas   # tests, lints and builds; leaves everything in dist/
tools/probar-wine.sh          # uses the viewer and installer under Wine, saves screenshots
tools/fuzz.sh 60              # feeds random files to the decoders for 60 seconds
tools/linux/empaquetar.sh     # builds the Linux version as .deb and .tar.gz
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
- [x] SVG
- [x] First published comparison, against ten other viewers
- [x] Tests with random files and with photos from real cameras and phones
- [x] Second comparison, also on a more modest laptop
- [x] [Website](https://zas.centeran.com/)
- [x] [First beta for macOS](https://github.com/reiterstahl/zas/releases/tag/v1.3.2-mac-beta)
- [x] Animated SVG
- [x] [First beta for Linux](https://github.com/reiterstahl/zas/releases/tag/v1.5.0-linux-beta)
- [ ] Stable version for macOS
- [ ] Stable version for Linux

## License

Zas is free software under the [GPL-3.0](LICENSE): you can use, study, share and modify it. If you distribute your own version, you must share its source code under the same license.

The installer includes `LICENCIAS.txt`, with the licenses of every library Zas uses. JPEG support is based in part on the work of the Independent JPEG Group.
