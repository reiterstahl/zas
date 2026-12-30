**English** · [Español](medicion.es.md)

# How we measure

Claiming to be the fastest means nothing without numbers. Zas ships its own benchmark tool, which treats every viewer the same way.

## Method

`medidor.exe` opens each viewer with a test photo and watches the screen through Desktop Duplication. The clock stops at the frame where the photo's magenta block appears. Nothing reported by the viewer itself is used.

- Precision is one frame: 16.7 ms at 60 Hz.
- The order of the viewers rotates on every run.
- The first run is reported separately, since it may include loading the program from disk.
- The photo is read beforehand, so every viewer finds it in the Windows cache.
- Between runs, the tool closes the process it opened. Viewers that were already open are skipped.
- Zas is measured full screen in three modes, ignoring your preferences: its default options (`Zas`), a see-through background (`Zas (traslúcido)`) and the opening effect (`Zas (con efecto)`).

The photos are generated on the spot and are always identical: 24 MP by default, plus 12 and 45 MP with `--completo`, which also adds the 12 MP one as an upright phone saves it: sideways, with a note saying it must be rotated. With `--foto file` you can measure others, such as the same ones in PNG or WebP. They must keep the magenta block in the center.

With 20 runs or more, the table adds the 95th percentile (P95): 19 out of 20 openings took that long or less.

`--detalle` opens each viewer three more times per photo and measures two other things:

- **Final image:** when the photo stops changing on screen. If a viewer starts with a blurry version, this is when the sharp one arrives.
- **Peak memory:** the most private memory ever requested by the viewer and every process it starts.

## Usage

Put `zas.exe` and `medidor.exe` in the same folder, close any open viewers, run `medidor.exe` and leave the computer alone until it finishes.

```
medidor.exe [--corridas 11] [--completo] [--detalle] [--foto file] [--solo Name] [--visor "Name=C:\path\viewer.exe"]
```

| Option | Meaning |
|---|---|
| `--corridas` | Number of runs per viewer |
| `--completo` | Also test the 12 and 45 MP photos, and a portrait one |
| `--detalle` | Also measure the final image and peak memory |
| `--solo` | Only viewers whose name contains this text |
| `--visor` | Add a viewer by path; can be repeated. `"Name=C:\path\viewer.exe\|@Class"` opens it as a double-click would, with the program that registered that class |

These are found automatically when installed in their usual folder: IrfanView, JPEGView, ImageGlass, FastStone, XnView MP, Honeyview, nomacs, qView, QuickView and Windows Photos. Add portable viewers with `--visor`.

Results are saved to `resultados/` (the tool's output is in Spanish):

- `resumen.md`: the comparison table.
- `medidas.csv`: every measurement.
- `detalles.csv`: with `--detalle`, the three extra openings of each viewer.
- `etapas-*.txt`: Zas's internal breakdown. Marks are in ms since Windows created the process; `dura_` entries are the length of each stage.

## Limitations

- Zas opens full screen while others open in a window, so Zas draws more pixels.
- A viewer that shows a blurry version first is timed from that version.
- Windows Photos is opened the way File Explorer does it, and always from scratch. In everyday use it may already be in memory.
- With the opening effect, the clock stops when the photo is big enough to be recognized, while it is still growing.
