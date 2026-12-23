<p align="center">
  <img src="docs/icon.png" width="128" height="128" alt="Ícono de Grabalo">
</p>

<h1 align="center">Grabalo</h1>

<p align="center">
  <b>Grabador de pantalla nativo para macOS, escrito en Rust.</b><br>
  Liviano, sin Electron, sin ffmpeg. Pantalla, ventana o área, con audio del sistema y micrófono.
</p>

<p align="center">
  <a href="README.md">English</a> · <b>Español</b> · <a href="README.pt-BR.md">Português</a>
</p>

<p align="center">
  <a href="#instalación">Instalación</a>
  &nbsp;·&nbsp;
  <a href="docs/BENCHMARKS.es.md">Cómo medimos</a>
  &nbsp;·&nbsp;
  <a href="docs/qa.md">Checklist de QA</a>
</p>

> [!NOTE]
> Grabalo está en desarrollo temprano. Lo que figura en **Funciones** existe hoy; lo de la **Hoja de ruta** todavía no. El aviso de corte automático y los atajos configurables tienen tests de lógica pero poca prueba manual: si algo falla, abrí un issue.

## Funciones

- **Tres modos de captura**: pantalla completa, una **ventana** específica, o un **área** que dibujás con el mouse (con un botón *Grabar* visible, también Enter o doble clic).
- **Audio**: del sistema y micrófono, en pistas separadas dentro del mismo archivo.
- **Pausa y reanudación** reales: el video no tiene el hueco, se recorta la pausa.
- **Cuenta regresiva** opcional (3, 5 o 10 s).
- **Atajos globales** configurables que funcionan con cualquier app en primer plano (por defecto `Ctrl+Opt+R` graba/detiene y `Ctrl+Opt+P` pausa).
- **Menu bar**: ícono en la barra con grabar, pausar, detener y abrir carpeta.
- **Webcam sobre el video** (picture-in-picture): círculo o cuadrado, en cualquier esquina y con tamaño ajustable. La cámara solo se enciende mientras grabás, y una vista previa flotante opcional te deja ver cómo salís.
- **Selector de micrófono**: el integrado, auriculares, USB o Bluetooth. Un interruptor apaga o enciende todo el audio.
- **No estorba**: la ventana puede ocultarse mientras grabás y queda una barra flotante (cronómetro, pausa, detener) que arrastrás donde quieras.
- **Te avisa qué falta**: si un permiso está denegado explica cómo arreglarlo, en vez de fallar en silencio.
- **Al terminar**: muestra el archivo en Finder, o abre la página de subida de YouTube lista para arrastrarlo.
- **Tres idiomas**: español, inglés y portugués. Sigue el idioma del sistema y, si no lo tiene, usa inglés; se cambia en Ajustes.
- **Formatos**: H.264 o HEVC, MP4 o MOV, a 24, 30 o 60 fps. Se codifica con `AVAssetWriter`, que usa el encoder de Apple (por hardware cuando el sistema lo permite).
- **No se graba a sí misma**: el panel y el selector de área quedan fuera del video.
- **Avisa si la grabación se corta sola** (por ejemplo, si cerrás la ventana que estás grabando) y conserva lo grabado hasta ese momento.
- **Ajustes** que se recuerdan: carpeta de destino, calidad, cursor, atajos. Si el archivo se corrompe, arranca con valores por defecto y guarda una copia.

## Liviana por diseño

Grabalo contra **Movavi Screen Recorder** 24.8.3, grabando la pantalla completa con audio del sistema:

|                      | Grabalo        | Movavi          | Grabalo usa |
| -------------------- | -------------- | --------------- | ----------- |
| CPU (un núcleo)      | **5,1 %**      | 19,7 %          | 74 % menos  |
| Memoria              | **62 MB**      | 163 MB          | 62 % menos  |
| Resolución grabada   | 3024 × 1964    | ≈ 1512 × 982    | 4× píxeles  |

<sub>Apple M5, macOS 26.5. Promedio de 3 corridas de 15 s cada una (CPU con `ps`, 100 % = un núcleo; Grabalo 4,8–5,4 %, Movavi 19,5–19,8 %). Grabalo: build release, H.264 a 30 fps, resolución Retina nativa. Movavi: 25 fps, *Scale down Retina* y *SuperSpeed* activados.</sub>

**Leé esto antes de citar los números.** Son honestos, pero tienen límites:

- **Escena casi estática.** ScreenCaptureKit solo entrega frames cuando la pantalla cambia; en la prueba, Grabalo escribió ~13 fps efectivos. Con contenido en movimiento constante (un video, una animación) el CPU de Grabalo sube. No medimos todavía ese caso.
- **Un solo equipo y una sola escena.** Con otro hardware o contenido los resultados van a variar.
- **Movavi varió entre mediciones**: una corrida anterior, con otra actividad en pantalla, dio 32 % de CPU y 355 MB. Usamos las tres corridas estables, que son las más favorables a Movavi.
- Mediciones hechas con el script [`scripts/bench.sh`](scripts/bench.sh). Los datos crudos y cómo repetirlas están en [docs/BENCHMARKS.es.md](docs/BENCHMARKS.es.md). Si tus resultados difieren, abrí un issue.

## Instalación

Todavía no hay binarios publicados. Compilá desde el código fuente.

Requisitos: **macOS** y [Rust](https://rustup.rs) 1.90 o superior. Pensada para macOS 15+ (el micrófono usa ScreenCaptureKit); probada únicamente en **macOS 26.5 con Apple Silicon**.

```sh
git clone https://github.com/diegonella/grabalo && cd grabalo
cargo run --release -p grabalo
```

Para generar un `Grabalo.app` con ícono: `scripts/bundle.sh`.

### Permisos

La primera vez macOS te va a pedir **Grabación de pantalla** y, si activás el micrófono, **Micrófono**. Si la grabación falla con un error de permisos, revisá *Ajustes del Sistema → Privacidad y seguridad*. El permiso se asigna a la app desde la que ejecutaste Grabalo (por ejemplo, tu terminal).

También hay una herramienta de línea de comandos para diagnosticar y grabar sin interfaz:

```sh
cargo run -p grabalo-cli -- doctor --request   # estado de permisos
cargo run -p grabalo-cli -- windows            # ventanas disponibles
cargo run -p grabalo-cli -- record --out prueba.mp4 --duration 5 --system-audio
```

## Arquitectura

Workspace de Cargo con arquitectura hexagonal:

| Crate | Responsabilidad |
| --- | --- |
| `grabalo-core` | Dominio puro, sin macOS: máquina de estados de la sesión, reloj de pausa, ajustes y puertos. |
| `grabalo-macos` | Adaptadores: ScreenCaptureKit, `AVAssetWriter`, permisos TCC. |
| `grabalo-cli` | Herramienta de línea de comandos sobre el motor. |
| `grabalo` | App de menu bar con egui. |

El pipeline es `SCStream → CMSampleBuffer → AVAssetWriter` propio (no `SCRecordingOutput`), porque hace falta controlar los timestamps para poder pausar.

## Hoja de ruta

Pendiente, en este orden aproximado: dibujo sobre la pantalla, capturas de pantalla y captura con scroll, programador de grabaciones, editor de recorte y exportación (GIF, M4A).

## Agradecimientos y aclaraciones

Grabalo es un proyecto **independiente**. No tiene relación, afiliación ni respaldo de Movavi, y no comparte código, íconos ni recursos con ningún otro producto. *Movavi* y *Movavi Screen Recorder* son marcas de sus respectivos dueños, y se mencionan solo para describir con qué se hizo la comparación de consumo.

Las funciones de Grabalo se inspiran en lo que hacen grabadores de pantalla como ese, y el formato de este README, en el de [Midulive](https://github.com/midudev/midulive).

## Licencia

[GNU GPL v3](LICENSE). Si distribuís una versión modificada, tiene que seguir siendo software libre bajo la misma licencia.
