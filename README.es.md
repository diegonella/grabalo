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
  <a href="https://github.com/diegonella/grabalo/releases/latest"><b>Descargar para macOS</b></a>
  &nbsp;·&nbsp;
  <a href="#instalación">Instalación</a>
  &nbsp;·&nbsp;
  <a href="docs/BENCHMARKS.es.md">Cómo medimos</a>
  &nbsp;·&nbsp;
  <a href="docs/qa.md">Checklist de QA</a>
</p>

<p align="center">
  <img src="docs/screenshot.es.png" width="320" alt="Ventana de Grabalo: modo de captura, audio, webcam, demora y el botón Grabar">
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

**Necesitás:** una Mac con **macOS 15 o superior** y **Apple Silicon**. Se probó únicamente en **macOS 26.5**.

Con [Homebrew](https://brew.sh):

```sh
brew install --cask diegonella/tap/grabalo
```

O a mano:

1. Descargá `Grabalo-…-macos-arm64.zip` desde [Releases](https://github.com/diegonella/grabalo/releases/latest).
2. Descomprimilo y movés **Grabalo** a Aplicaciones.
3. Abrilo. La app está firmada y notarizada por Apple, así que macOS la abre sin advertencias.

Grabalo es una **app de la barra de menú**: no tiene ícono en el Dock. Buscá el puntito en la barra de menú; su menú tiene *Mostrar Grabalo*, *Grabar pantalla*, *Pausar* y *Detener*. El atajo por defecto para empezar y terminar es `Ctrl+Opt+R`.

### Compilar desde el código

No hace falta para usar Grabalo. Es para desarrolladores y lleva unos minutos. No necesitás saber Rust.

1. **Instalá las herramientas de línea de comandos de Apple** (compilador y linker). Una ventana te va a pedir confirmación:

   ```sh
   xcode-select --install
   ```

2. **Instalá Rust** (1.90 o superior) y después **cerrá y volvé a abrir la terminal**:

   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

3. **Descargá y compilá la app.** La primera compilación construye todas las dependencias y puede tardar varios minutos:

   ```sh
   git clone https://github.com/diegonella/grabalo
   cd grabalo
   scripts/bundle.sh
   ```

   Termina mostrando la ruta de la app lista, `target/grabalo.app`. Puede aparecer un aviso sobre la firma; se explica [más abajo](#firma-y-permisos-que-vuelven-a-pedirse).

4. **Abrila** (si querés, copiala antes a Aplicaciones):

   ```sh
   cp -R target/grabalo.app /Applications/    # opcional
   open target/grabalo.app
   ```

¿Preferís no armar el `.app`? También sirve `cargo run --release -p grabalo`, pero macOS les da los permisos a tu terminal y no a Grabalo.

### Permisos

- **Grabación de pantalla** es obligatorio. Si falta, la app lo avisa y muestra un botón que abre *Ajustes del Sistema → Privacidad y seguridad → Grabación de pantalla*. Activá **Grabalo** ahí y **volvé a abrir la app**: macOS aplica este permiso solo a las apps que arrancan después.
- **Micrófono** y **Cámara** se piden la primera vez que los usás. Si negás alguno, Grabalo te avisa y sigue funcionando sin eso.

### Firma y permisos que vuelven a pedirse

Esta sección solo aplica si compilás desde el código: la versión que descargás ya está firmada y notarizada por Apple.

`scripts/bundle.sh` firma la app con un certificado llamado `grabalo-dev`. Si no existe en tu Mac, firma *ad-hoc* y muestra un aviso. Funciona, pero macOS considera que cada recompilación es otra app y **te pide el permiso de Grabación de pantalla de nuevo cada vez**. Si compilás una sola vez, ignorá esto. Si recompilás seguido, creá el certificado una vez: *Acceso a Llaveros → Asistente de Certificados → Crear un certificado…*, con el nombre `grabalo-dev` y el tipo **Firma de código**; el script lo usa solo a partir de ahí.

### Dónde queda cada cosa y cómo desinstalar

- Las grabaciones van a `~/Movies/grabalo`, salvo que elijas otra carpeta en Ajustes.
- Los ajustes están en `~/Library/Application Support/dev.grabalo.grabalo/`.
- Para desinstalar, corré `brew uninstall --cask grabalo` (o borrá `Grabalo.app`) y borrá esa carpeta de ajustes. Tus grabaciones no se tocan.

### Si grabar no hace nada

Primero verificá que **Grabalo** esté activado en *Ajustes del Sistema → Privacidad y seguridad → Grabación de pantalla* y volvé a abrir la app. Si está activado y sigue sin hacer nada, reiniciá el permiso y concedelo de nuevo:

```sh
tccutil reset ScreenCapture dev.grabalo.app
```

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
