# Duck Image vs Microsoft Photos - performance benchmark

Generated: 2026-12-22 12:47:07

## Environment

| Item | Value |
| --- | --- |
| OS | Microsoft Windows 10 Pro (10.0.19045) |
| CPU | Intel(R) Core(TM) i5-2310 CPU @ 2.90GHz |
| RAM | 8 GB |
| Duck Image | `Duck Image\duck-image.exe` (7.69 MB, SHA256 `73DB127465EA6AD41869B9424F54657E6355EAB8B934AAB21FA64C51ACD40CA3`) |
| Microsoft Photos | 2026.11090.22001.0 (`Microsoft.Windows.Photos_2026.11090.22001.0_x64__8wekyb3d8bbwe`) |
| Test assets | 4000x3000 (12 MP), 6000x4000 (24 MP), 8000x6000 (48 MP) JPEGs; 8 navigation images (1600x1200) |

## Time to first painted frame (JPEG)

Median (min-max) in milliseconds from launch until the test image colour is painted in the centre of the window.

| Image | App | Runs | Window appears (ms) | First frame painted (ms) |
| --- | --- | ---: | ---: | ---: |
| 12 MP | Duck Image | 3 | 386.0 (354.1-1024.6) | 548.1 (525.6-1229.4) |
| 12 MP | Microsoft Photos | 3 | 976.2 (922.6-1631.5) | 1596.3 (1580.4-3023.5) |
| 24 MP | Duck Image | 5 | 397.8 (372.5-401.0) | 683.1 (671.7-694.1) |
| 24 MP | Microsoft Photos | 5 | 931.8 (902.3-976.3) | 1609.6 (1598.0-1906.1) |
| 48 MP | Duck Image | 3 | 384.7 (381.6-607.3) | 1028.7 (979.0-1306.8) |
| 48 MP | Microsoft Photos | 3 | 1060.1 (996.5-1169.5) | 1917.6 (1712.5-1985.5) |

## Startup and memory after loading a 24 MP JPEG

| Metric | Duck Image | Microsoft Photos |
| --- | ---: | ---: |
| Window appears (ms) | 397.8 (372.5-401.0) | 931.8 (902.3-976.3) |
| First frame painted (ms) | 683.1 (671.7-694.1) | 1609.6 (1598.0-1906.1) |
| Working set - viewer process (MB) | 181.9 (181.8-185.9) | 160.4 (158.8-170.0) |
| Working set - all app processes (MB) | 181.9 (181.8-185.9) | 160.6 (159.7-208.9) |
| Private bytes - viewer process (MB) | 308.8 (308.1-312.3) | 188.3 (187.0-199.0) |
| Private bytes - all app processes (MB) | 308.8 (308.1-312.3) | 188.9 (187.0-218.5) |
| Peak working set - all app processes (MB) | 274.3 (274.2-277.6) | 160.6 (159.7-209.4) |
| CPU time after load (ms) | 859.4 (828.1-906.2) | 3171.9 (2937.5-3546.9) |

## Folder navigation (Right Arrow, next image)

Each of 7 steps waits until the next image colour is painted. Median per-step latency in milliseconds.

| App | Runs | Completed | Median step (ms) | Fastest step (ms) | Slowest step (ms) | All steps (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Duck Image | 2 | 2 / 2 | 60.0 (48.6-94.1) | 48.6 | 94.1 | 67, 59, 94, 90, 71, 60, 51, 62, 56, 49, 60, 58, 52, 61 |
| Microsoft Photos | 2 | 2 / 2 | 124.5 (59.3-218.7) | 59.3 | 218.7 | 219, 193, 170, 160, 175, 196, 150, 99, 59, 85, 75, 92, 66, 75 |

## Modern format support probe (AVIF / HEIC)

Whether the viewer painted the generated image within 8 seconds.

| Format | Duck Image | Microsoft Photos |
| --- | --- | --- |
| AVIF | rendered | not rendered (codec extension missing or unsupported) |
| HEIC | rendered | not rendered (codec extension missing or unsupported) |

## Method and caveats

- Both apps are launched on the same machine, back-to-back, with the same generated image files. Microsoft Photos is opened through its `ms-photos:viewer?fileName=` protocol, matching how Windows invokes it for a file.
- "First frame painted" uses a centre-colour probe over the window, so it includes process startup, UI creation, image decode, and first paint. It is an end-to-end responsiveness metric rather than a pure codec benchmark.
- Working set and private bytes are sampled 250 ms after the first frame appears; Photos reports both its viewer process and all new Photos processes (viewer + helper).
- Tests run with the normal file cache. First runs are effectively colder than later runs; median values are reported to reduce noise.
- The format probe reflects this machine at run time. Microsoft Photos needs the AV1/HEVC Video Extensions installed from the Store to display AVIF/HEIC; Duck Image decodes them with its bundled FFmpeg.
- Duck Image is launched from a staged copy in `.work\duck-image-bench` (same executable bytes) so the benchmark never writes to a packaged `data\settings.json`.
- Raw per-run data is in `results\latest.csv`. Run with `-Runs`, `-MatrixRuns`, `-NavRuns` to increase sample sizes.

