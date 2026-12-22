# Performance comparison: Duck Image vs Microsoft Photos

This folder contains a reproducible, end-to-end benchmark comparing Duck Image
with Microsoft Photos on the same Windows machine.

## What is measured

- **Time to window** — launch until a normal-sized application window appears.
- **Time to first painted frame** — launch until the generated test image's
  centre colour is actually painted in the window (startup + decode + first
  paint, not just codec time).
- **Memory** — working set and private bytes for the viewer process and for
  all processes belonging to the app (Photos uses a helper process too), plus
  peak working set.
- **CPU time** — total processor time used by the app processes shortly after
  load.
- **Folder navigation** — Right Arrow through a folder of 8 colour-coded
  images; each step waits until the next image colour is painted.
- **Modern format probe** — whether each viewer paints a generated AVIF and
  HEIC within 8 seconds. Microsoft Photos needs the Store AV1/HEVC extensions
  for these; Duck Image uses its bundled FFmpeg.

## Running

From the repository root (use the packaged release binary by default):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tests\benchmarks\performance\Compare-Photos.ps1
```

Useful options:

```powershell
# Compare a different binary
... Compare-Photos.ps1 -DuckExe .build\target\debug\duck-image.exe

# More repetitions for a steadier median
... Compare-Photos.ps1 -Runs 7 -MatrixRuns 5 -NavRuns 3

# Leave running Duck Image / Photos instances untouched instead of closing them
... Compare-Photos.ps1 -CloseExisting:$false

# Skip the AVIF/HEIC probe
... Compare-Photos.ps1 -SkipFormatCheck
```

The script generates its test assets in `.work\` (git-ignored) on first run:
12 MP (4000x3000), 24 MP (6000x4000), and 48 MP (8000x6000) JPEGs plus eight
1600x1200 navigation JPEGs. It also launches a staged copy of the Duck Image
executable from `.work\duck-image-bench\` so your packaged `data\settings.json`
is never modified by benchmark runs.

## Output

- `results\latest.md` — human-readable report with medians and ranges.
- `results\latest.csv` — raw per-run measurements.

The benchmark is intentionally end-to-end and uses screen/PrintWindow probes.
That includes window creation and first paint, so absolute numbers depend on
the machine and session; compare the two apps from the same run rather than
across machines. Both apps are measured back-to-back with the same files.
