# Duck Image vs Microsoft Photos - performance benchmark

Generated: 2026-12-22 13:20:13

## Environment

| Item | Value |
| --- | --- |
| OS | Microsoft Windows 10 Pro (10.0.19045) |
| CPU | Intel(R) Core(TM) i5-2310 CPU @ 2.90GHz |
| RAM | 8 GB |
| Duck Image | `Duck Image\duck-image.exe` (7.7 MB, SHA256 `DFF890607A0782BEA171010316BBD532CBBFB2B14A4EF1D76E5286E58D590793`) |
| Microsoft Photos | 2026.11090.22001.0 (`Microsoft.Windows.Photos_2026.11090.22001.0_x64__8wekyb3d8bbwe`) |
| Test assets | 4000x3000 (12 MP), 6000x4000 (24 MP), 8000x6000 (48 MP) JPEGs; 8 navigation images (1600x1200) |

## Time to first painted frame (JPEG)

Median (min-max) in milliseconds from launch until the test image colour is painted in the centre of the window.

| Image | App | Runs | Window appears (ms) | First frame painted (ms) |
| --- | --- | ---: | ---: | ---: |
| 12 MP | Duck Image | 3 | 432.0 (405.2-1309.7) | 640.6 (593.9-1509.4) |
| 12 MP | Microsoft Photos | 3 | 1206.7 (1142.2-1989.3) | 2044.2 (1974.7-3026.6) |
| 24 MP | Duck Image | 5 | 433.0 (402.6-528.2) | 781.0 (745.2-873.9) |
| 24 MP | Microsoft Photos | 5 | 1174.4 (1141.7-1484.9) | 1978.2 (1920.7-2323.4) |
| 48 MP | Duck Image | 3 | 450.4 (403.2-468.8) | 1146.5 (1100.5-1215.5) |
| 48 MP | Microsoft Photos | 3 | 1189.9 (1188.3-1231.5) | 2016.2 (1951.3-2210.6) |

## Startup and memory after loading a 24 MP JPEG

| Metric | Duck Image | Microsoft Photos |
| --- | ---: | ---: |
| Window appears (ms) | 433.0 (402.6-528.2) | 1174.4 (1141.7-1484.9) |
| First frame painted (ms) | 781.0 (745.2-873.9) | 1978.2 (1920.7-2323.4) |
| Working set - viewer process (MB) | 90.5 (86.7-90.6) | 153.5 (150.9-154.7) |
| Working set - all app processes (MB) | 90.5 (86.7-90.6) | 155.4 (151.1-156.5) |
| Private bytes - viewer process (MB) | 216.8 (213.5-218.2) | 182.5 (180.8-185.5) |
| Private bytes - all app processes (MB) | 216.8 (213.5-218.2) | 183.6 (180.9-187.1) |
| Peak working set - all app processes (MB) | 250.5 (250.4-250.7) | 155.4 (151.1-156.5) |
| CPU time after load (ms) | 890.6 (859.4-953.1) | 3437.5 (3328.1-3562.5) |

## Folder navigation (Right Arrow, next image)

Each of 7 steps waits until the next image colour is painted. Median per-step latency in milliseconds.

| App | Runs | Completed | Median step (ms) | Fastest step (ms) | Slowest step (ms) | All steps (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Duck Image | 2 | 2 / 2 | 79.0 (54.6-110.9) | 54.6 | 110.9 | 111, 69, 60, 55, 92, 91, 72, 70, 82, 98, 76, 89, 88, 60 |
| Microsoft Photos | 2 | 1 / 2 | 95.4 (66.6-128.1) | 66.6 | 128.1 | 128, 93, 67, 95, 99, 114, 82 |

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

