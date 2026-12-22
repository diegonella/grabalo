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

- [ ] Ajustes → Webcam: activar. Aparece el diálogo de Cámara la primera vez; al aceptar, el panel muestra la vista previa (círculo, 56 pt) con "Webcam activa".
- [ ] Rechazar el permiso: el panel avisa, la opción vuelve a quedar desactivada y no vuelve a pedir en el próximo arranque.
- [ ] Cambiar forma (círculo/cuadrado), tamaño y esquina: la vista previa cambia de forma al instante; la cámara **no** se reinicia (el punto verde no parpadea).
- [ ] Con más de una cámara conectada aparece el selector; elegir otra cambia la imagen.
- [ ] Grabar pantalla completa: en el MP4 el PiP está en la esquina elegida, con el mismo recorte que la vista previa.
- [ ] Repetir en modo **Ventana** y en modo **Área** (el PiP va dentro del frame grabado, no de la pantalla).
- [ ] `Ctrl+Opt+W` durante la grabación oculta el PiP (la vista previa dice "Oculta") y volver a apretarlo lo muestra; el video lo refleja desde ese instante.
- [ ] Pausar y reanudar con la webcam activa no deja un frame congelado ni un salto de imagen.
- [ ] Desactivar la webcam en Ajustes apaga el punto verde de la cámara.
- [ ] Cerrar Grabalo con la webcam activa apaga la cámara.
- [ ] Abrir un `settings.toml` anterior a esta versión: carga sin errores y la webcam queda desactivada.
