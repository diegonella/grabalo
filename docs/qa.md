# QA manual — Fase 1 (motor de grabación)

Todo esto requiere el permiso de **Grabación de pantalla** para la app de terminal
desde la que corrés el binario (macOS lo asocia al proceso padre).

```bash
cd ~/RustProjects/grabalo
cargo build -p grabalo-cli
CLI=./target/debug/grabalo-cli
```

## 0. Permisos
```bash
$CLI doctor        # debe decir: Grabación de pantalla: OK
$CLI displays      # lista "<id>  <w>x<h> pt"
```
Si dice SIN PERMISO: Ajustes del Sistema > Privacidad y seguridad > Grabación de
pantalla > activar tu terminal > reiniciar la terminal.

## 1. Grabación simple (5 s)
```bash
$CLI record --out /tmp/t1.mp4 --duration 5
ffprobe -v error -show_entries stream=codec_name,width,height,r_frame_rate:format=duration /tmp/t1.mp4
```
Esperado: `h264`, ancho/alto PARES y = puntos x escala Retina, duración ≈ 5 s.

## 2. Pausa (lo más delicado)
```bash
$CLI record --out /tmp/t2.mp4 --duration 10 --pause-at 3 --pause-for 4
ffprobe -v error -show_entries format=duration /tmp/t2.mp4
```
Esperado: duración ≈ **6 s** (10 − 4). Si da ≈ 10, la pausa no descarta frames;
si el video se congela o salta, revisar `PauseClock` / `retime` en `writer.rs`.
Tip: mové algo en pantalla durante la pausa y verificá que NO aparece en el video.

## 3. Audio
```bash
$CLI record --out /tmp/t3.mp4 --duration 5 --system-audio --mic
ffprobe -v error -show_entries stream=codec_type,codec_name /tmp/t3.mp4
```
Esperado: 1 stream video + 2 streams `aac`. Reproducí algo con sonido durante la prueba.

## 4. Códecs / contenedor
```bash
$CLI record --out /tmp/t4.mov --duration 3 --hevc
```
Esperado: `hevc` dentro de un `.mov`.

## 5. Archivo existente
Repetir el comando 1 con el mismo `--out`: debe fallar con "ya existe", sin pisar nada.

## Webcam (PiP)

Requiere cámara y el permiso de **Cámara**. Lo que ya se verifica sin cámara: `grabalo-cli record --pip-selftest` dibuja un frame sintético de cuatro colores y se comprueba en el MP4 que cada color cae en el píxel que predice la geometría.

- [ ] Activar "Webcam" (panel principal o Ajustes): **no** se enciende la cámara todavía (sin punto verde, sin vista previa). Al tocar Grabar aparece el diálogo de Cámara la primera vez.
- [ ] Rechazar el permiso: el panel avisa, la opción vuelve a quedar desactivada y no vuelve a pedir en el próximo arranque.
- [ ] Con la cuenta regresiva (3 s o más) y la webcam activa, el panel muestra tu imagen para encuadrarte; al terminar la grabación la cámara se apaga (el punto verde desaparece).
- [ ] Cambiar forma (círculo/cuadrado), tamaño y esquina antes de grabar: se aplican a la grabación siguiente.
- [ ] Con más de una cámara conectada aparece el selector; elegir otra cambia la imagen.
- [ ] Grabar pantalla completa: en el MP4 el PiP está en la esquina elegida, con el mismo recorte que la vista previa.
- [ ] Repetir en modo **Ventana** y en modo **Área** (el PiP va dentro del frame grabado, no de la pantalla).
- [ ] `Ctrl+Opt+W` durante la grabación oculta el PiP (la vista previa dice "Oculta") y volver a apretarlo lo muestra; el video lo refleja desde ese instante.
- [ ] Pausar y reanudar con la webcam activa no deja un frame congelado ni un salto de imagen.
- [ ] En reposo (sin grabar) el punto verde de la cámara **nunca** está encendido, con la webcam activada o no.
- [ ] Cerrar Grabalo en plena grabación con webcam apaga la cámara.
- [ ] Ocultar el PiP con `Ctrl+Opt+W`, parar y grabar de nuevo: la nueva grabación arranca con el PiP visible.
- [ ] Abrir un `settings.toml` anterior a esta versión: carga sin errores y la webcam queda desactivada.

## Micrófono (selección de dispositivo)

- [ ] Con "Micrófono" activado aparece el selector debajo de los toggles; con él apagado, no.
- [ ] El selector lista el micrófono de la Mac y los auriculares/USB conectados, y marca el predeterminado.
- [ ] Enchufar unos auriculares con la app abierta: aparecen en la lista en unos 4 s, sin reiniciar.
- [ ] Elegir los auriculares, grabar hablando: la voz se oye en el archivo (no la del micrófono de la Mac).
- [ ] Elegir el micrófono de la Mac con auriculares puestos: se graba el de la Mac.
- [ ] Reiniciar la app: recuerda la elección.
- [ ] Desenchufar el micrófono elegido y grabar: usa el predeterminado y el selector avisa; la grabación no falla.
- [ ] Bluetooth: al usar el micrófono de unos auriculares Bluetooth, macOS baja la calidad del audio que *escuchás* (perfil de llamada). Es del sistema, no de Grabalo.
- [ ] Verificar sin cortes: `scripts/audio_gaps.py archivo.mp4` debe decir 0 huecos en cada pista.
- [ ] Si se pide micrófono y no llega audio, el panel dice "no se grabó el micrófono".

## Idioma

- [ ] Con el sistema en español, inglés o portugués y el selector en "Automático", la app arranca en ese idioma.
- [ ] Con el sistema en otro idioma (por ejemplo francés o japonés), la app arranca en **inglés**.
- [ ] Ajustes → Idioma: elegir otro cambia todo el panel al instante, sin reiniciar.
- [ ] El menú del ícono de la barra (Mostrar, Grabar, Pausar/Reanudar, Detener, Abrir carpeta, Salir) cambia de idioma al instante, también mientras graba.
- [ ] La mini barra (tooltips), el selector de área y los avisos de permisos aparecen en el idioma elegido.
- [ ] Reiniciar la app: recuerda la elección. Un `settings.toml` anterior a esta opción arranca en "Automático".
- [ ] Revisar el portugués con una persona que lo hable (lo escribió una IA).

## Permisos

- [ ] Sin permiso de Grabación de pantalla: el panel lo explica con el botón "Abrir Ajustes del Sistema" y Grabar queda deshabilitado.
- [ ] Con micrófono o cámara denegados: aviso sin bloquear la grabación.
- [ ] Conceder el permiso en Ajustes del Sistema: el aviso desaparece en unos 3 s.

## Ocultar la ventana y mini barra

- [ ] Con "Ocultar la ventana mientras grabo" activado: al grabar, la ventana se oculta y aparece la mini barra arriba al centro.
- [ ] La mini barra muestra cronómetro, pausa/reanudar y detener; se puede arrastrar y recuerda dónde la dejaste.
- [ ] Al detener (o si la grabación se interrumpe) la ventana vuelve sola.
- [ ] La mini barra y la vista previa flotante **no aparecen en el video** (extraer un cuadro con `ffmpeg` y mirarlo).
- [ ] Menú del ícono → "Mostrar Grabalo" trae la ventana al frente aunque otras la tapen.

## Al terminar

- [ ] El mensaje muestra el nombre del archivo; "Mostrar en Finder" lo selecciona.
- [ ] "Subir a YouTube" abre la página de subida en el navegador y deja el archivo seleccionado en Finder.
- [ ] Si el archivo se borró o movió, ambos botones avisan en vez de abrir otra cosa.
