# Cómo se midió el consumo

[English](BENCHMARKS.md) · **Español**

Todo es reproducible con [`scripts/bench.sh`](../scripts/bench.sh).

## Entorno

- Apple M5, macOS 26.5.
- Grabalo: build `--release`, H.264, 30 fps, 3024×1964 (Retina nativo), audio del sistema.
- Movavi Screen Recorder 24.8.3: 25 fps, *Scale down Retina video recordings* activado, *SuperSpeed conversion* activado, pantalla completa.
- Una sola aplicación grabando a la vez. Pantalla casi quieta (escritorio con un editor y una terminal).

## Método

```sh
# con la app ya grabando (comprobá que el archivo de salida esté creciendo):
scripts/bench.sh grabalo 15          # Grabalo
scripts/bench.sh ScreenRecorder 15   # Movavi
```

El script muestrea `ps -o %cpu,rss` cada segundo y reporta promedio y pico. `%CPU` es relativo a **un** núcleo (100 % = un núcleo completo). Repetimos 3 veces cada una.

## Datos crudos

| Corrida | Grabalo CPU | Grabalo RAM | Movavi CPU | Movavi RAM |
| --- | --- | --- | --- | --- |
| 1 | 5,4 % | 64 MB | 19,5 % | 163 MB |
| 2 | 5,1 % | 62 MB | 19,7 % | 163 MB |
| 3 | 4,8 % | 61 MB | 19,8 % | 163 MB |

Grabalo en reposo (sin grabar): 0,0 % de CPU, 52–95 MB.

Archivo resultante de Grabalo: H.264 3024×1964, AAC, 91 s, 3,55 Mbps, **~13 fps efectivos** (frame rate variable: la pantalla casi no cambiaba).

## Limitaciones conocidas

1. **ScreenCaptureKit emite frames solo cuando algo cambia.** Una escena estática produce menos frames que una con movimiento y, por lo tanto, menos trabajo de codificación. No sabemos cuántos frames produjo Movavi.
2. **No se midió una escena con movimiento constante** (video, animación). Es la prueba que falta y la más exigente.
3. **Movavi varió entre mediciones.** Una corrida anterior, con otra actividad en pantalla, dio 32 % de CPU y 355 MB de RAM; no se incluyó en la tabla.
4. Un solo equipo. No se midió GPU ni energía.
5. Las resoluciones difieren por la opción *Scale down Retina* de Movavi: Grabalo codifica 4 veces más píxeles.
6. Una de las primeras tres corridas de Grabalo se descartó porque la app no estaba grabando (solo en reposo); está documentado para que no se repita ese error: **verificá siempre que el archivo crezca antes de medir**.
