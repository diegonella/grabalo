# How resource usage was measured

**English** · [Español](BENCHMARKS.es.md)

Everything is reproducible with [`scripts/bench.sh`](../scripts/bench.sh).

## Environment

- Apple M5, macOS 26.5.
- Grabalo: `--release` build, H.264, 30 fps, 3024×1964 (native Retina), system audio.
- Movavi Screen Recorder 24.8.3: 25 fps, *Scale down Retina video recordings* on, *SuperSpeed conversion* on, full screen.
- Only one application recording at a time. Nearly still screen (a desktop with an editor and a terminal).

## Method

```sh
# with the app already recording (check that the output file keeps growing):
scripts/bench.sh grabalo 15          # Grabalo
scripts/bench.sh ScreenRecorder 15   # Movavi
```

The script samples `ps -o %cpu,rss` once a second and reports the average and the peak. `%CPU` is relative to **one** core (100 % = one full core). Each app was measured 3 times.

## Raw data

| Run | Grabalo CPU | Grabalo RAM | Movavi CPU | Movavi RAM |
| --- | --- | --- | --- | --- |
| 1 | 5.4 % | 64 MB | 19.5 % | 163 MB |
| 2 | 5.1 % | 62 MB | 19.7 % | 163 MB |
| 3 | 4.8 % | 61 MB | 19.8 % | 163 MB |

Grabalo idle (not recording): 0.0 % CPU, 52–95 MB.

Resulting Grabalo file: H.264 3024×1964, AAC, 91 s, 3.55 Mbps, **~13 effective fps** (variable frame rate: the screen barely changed).

## Known limitations

1. **ScreenCaptureKit only emits frames when something changes.** A static scene produces fewer frames than a moving one and therefore less encoding work. We do not know how many frames Movavi produced.
2. **A constantly moving scene (video, animation) was not measured.** It is the missing test, and the most demanding one.
3. **Movavi varied between measurements.** An earlier run, with different activity on screen, gave 32 % CPU and 355 MB RAM; it is not in the table.
4. One machine only. GPU and energy were not measured.
5. The resolutions differ because of Movavi's *Scale down Retina* option: Grabalo encodes 4 times the pixels.
6. One of the first three Grabalo runs was discarded because the app was not recording (only idle). It is documented so the mistake is not repeated: **always check that the output file is growing before measuring**.
