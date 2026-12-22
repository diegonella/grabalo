use std::error::Error;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use grabalo_core::pip::{PipCorner, PipShape, PipSize};
use grabalo_core::ports::{CaptureTarget, Container, RecordingConfig, RecordingEngine, VideoCodec};
use grabalo_macos::camera::{self, Camera, SharedCamera, WebcamFeed};
use grabalo_macos::engine::MacEngine;
use grabalo_macos::permissions::MediaAccess;
use grabalo_macos::{content, permissions};

#[derive(Parser)]
#[command(name = "grabalo-cli", about = "Motor de grabación de grabalo, sin UI")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Lista las cámaras conectadas.
    Cameras,
    /// Lista los micrófonos conectados.
    Microphones,
    /// Muestra el estado de los permisos. Por defecto solo consulta: no
    /// registra la app en Ajustes ni dispara diálogos.
    Doctor {
        /// Pide el permiso de verdad: registra la app en la lista de
        /// Grabación de pantalla y muestra el diálogo del sistema.
        #[arg(long)]
        request: bool,
    },
    /// Lista los displays disponibles.
    Displays,
    /// Lista las ventanas que se pueden grabar.
    Windows,
    /// Graba un display completo a un archivo.
    Record {
        /// ID del display (ver `displays`). Por defecto, el primero.
        #[arg(long, conflicts_with = "window")]
        display: Option<u32>,
        /// ID de una ventana (ver `windows`): graba solo esa ventana.
        #[arg(long)]
        window: Option<u32>,
        /// Archivo de salida (.mp4 o .mov). No debe existir.
        #[arg(long)]
        out: PathBuf,
        /// Segundos de reloj que dura la sesión, pausas incluidas.
        #[arg(long, default_value_t = 5)]
        duration: u64,
        #[arg(long, default_value_t = 30)]
        fps: u32,
        /// Graba el audio del sistema.
        #[arg(long)]
        system_audio: bool,
        /// Graba el micrófono.
        #[arg(long)]
        mic: bool,
        /// ID del micrófono (ver `microphones`). Por defecto, el predeterminado del sistema.
        #[arg(long, requires = "mic")]
        mic_device: Option<String>,
        /// Usa HEVC en lugar de H.264.
        #[arg(long)]
        hevc: bool,
        /// Segundo en que pausa (para probar la pausa).
        #[arg(long)]
        pause_at: Option<u64>,
        /// Cuántos segundos dura la pausa.
        #[arg(long, default_value_t = 0)]
        pause_for: u64,
        /// Autotest del picture-in-picture SIN cámara: dibuja un frame sintético
        /// de cuatro colores (rojo, verde, azul, amarillo) abajo a la derecha.
        #[arg(long)]
        pip_selftest: bool,
        /// Dibuja la webcam real (abajo a la derecha, círculo grande). Pide el permiso de cámara.
        #[arg(long, conflicts_with = "pip_selftest")]
        webcam: bool,
        /// ID de la cámara (ver `cameras`). Por defecto, la predeterminada.
        #[arg(long, requires = "webcam")]
        camera: Option<String>,
    },
}

fn main() -> Result<(), Box<dyn Error>> {
    // La CLI no tiene NSApplication: sin esto, grabar una ventana aborta el proceso.
    permissions::init_window_server();

    match Cli::parse().command {
        Cmd::Microphones => {
            let mics = grabalo_macos::microphones::list_microphones();
            if mics.is_empty() {
                println!("No hay micrófonos conectados.");
            }
            for m in mics {
                let mark = if m.is_default {
                    "  (predeterminado)"
                } else {
                    ""
                };
                println!("{}  {}{}", m.id, m.name, mark);
            }
            Ok(())
        }
        Cmd::Cameras => {
            let cameras = camera::list_cameras();
            if cameras.is_empty() {
                println!("No hay cámaras conectadas.");
            }
            for c in cameras {
                println!("{}  {}", c.id, c.name);
            }
            Ok(())
        }
        Cmd::Doctor { request } => {
            let mut screen = permissions::screen_recording_granted();
            if !screen && request {
                println!("Pidiendo permiso de Grabación de pantalla...");
                screen = permissions::request_screen_recording();
            }
            println!(
                "Grabación de pantalla: {}",
                if screen { "OK" } else { "SIN PERMISO" }
            );
            if !screen {
                println!(
                    "  -> Ajustes del Sistema > Privacidad y seguridad > Grabación de pantalla"
                );
                if request {
                    println!("  Activá tu terminal en la lista y reiniciala.");
                } else {
                    println!(
                        "  Consultar no registra la app en esa lista: usá `doctor --request`."
                    );
                }
            }

            let mut mic = permissions::microphone_status();
            if mic == MediaAccess::NotDetermined && request {
                println!("Pidiendo permiso de Micrófono...");
                permissions::request_microphone();
                mic = permissions::microphone_status();
            }
            let label = match mic {
                MediaAccess::Authorized => "OK",
                MediaAccess::NotDetermined => "SIN PEDIR (usá `doctor --request`)",
                MediaAccess::Denied => "DENEGADO (Ajustes > Privacidad > Micrófono)",
                MediaAccess::Restricted => "RESTRINGIDO por política del sistema",
            };
            println!("Micrófono: {label}");
            Ok(())
        }
        Cmd::Displays => {
            for d in content::list_displays()? {
                println!("{}  {}x{} pt", d.id, d.width, d.height);
            }
            Ok(())
        }
        Cmd::Windows => {
            for w in content::list_windows()? {
                println!("{}  {:.0}x{:.0}  {}", w.id, w.width, w.height, w.label());
            }
            Ok(())
        }
        Cmd::Record {
            display,
            window,
            out,
            duration,
            fps,
            system_audio,
            mic,
            mic_device,
            hevc,
            pause_at,
            pause_for,
            pip_selftest,
            webcam,
            camera,
        } => record(RecordArgs {
            display,
            window,
            out,
            duration,
            fps,
            system_audio,
            mic,
            mic_device,
            hevc,
            pause_at,
            pause_for,
            pip_selftest,
            webcam,
            camera,
        }),
    }
}

struct RecordArgs {
    display: Option<u32>,
    window: Option<u32>,
    out: PathBuf,
    duration: u64,
    fps: u32,
    system_audio: bool,
    mic: bool,
    mic_device: Option<String>,
    hevc: bool,
    pause_at: Option<u64>,
    pause_for: u64,
    pip_selftest: bool,
    webcam: bool,
    camera: Option<String>,
}

fn record(a: RecordArgs) -> Result<(), Box<dyn Error>> {
    let target = match (a.window, a.display) {
        (Some(id), _) => CaptureTarget::Window { id },
        (None, Some(id)) => CaptureTarget::Display { id },
        (None, None) => CaptureTarget::Display {
            id: content::list_displays()?
                .first()
                .map(|d| d.id)
                .ok_or("no se encontró ningún display")?,
        },
    };

    let mut config = RecordingConfig::new(target, a.out);
    config.fps = a.fps;
    config.capture_system_audio = a.system_audio;
    config.capture_microphone = a.mic;
    config.microphone_device = a.mic_device.clone();
    config.container = match config.output.extension().and_then(|e| e.to_str()) {
        Some("mov") => Container::Mov,
        _ => Container::Mp4,
    };
    if a.hevc {
        config.codec = VideoCodec::Hevc;
    }

    let mut engine = MacEngine::new();
    // La sesión tiene que vivir hasta el final de la grabación: al soltarla se apaga la cámara.
    let mut live_camera: Option<Camera> = None;
    if a.webcam {
        println!("Encendiendo la cámara (puede pedir permiso)...");
        let cam = Camera::start(a.camera.as_deref())?;
        let shared = cam.shared();
        let waited = Instant::now();
        while shared.frames() == 0 {
            if waited.elapsed() > Duration::from_secs(8) {
                return Err("la cámara no entregó ningún frame en 8 s".into());
            }
            sleep(Duration::from_millis(50));
        }
        println!(
            "Cámara lista ({} ms hasta el primer frame).",
            waited.elapsed().as_millis()
        );
        engine.set_webcam(Some(WebcamFeed {
            camera: Arc::clone(&shared),
            visible: Arc::new(AtomicBool::new(true)),
            shape: PipShape::Circle,
            corner: PipCorner::BottomRight,
            fraction: PipSize::Large.fraction(),
        }));
        live_camera = Some(cam);
    }
    if a.pip_selftest {
        let camera = Arc::new(SharedCamera::default());
        camera.push_synthetic_frame(640, 360);
        engine.set_webcam(Some(WebcamFeed {
            camera,
            visible: Arc::new(AtomicBool::new(true)),
            shape: PipShape::Circle,
            corner: PipCorner::BottomRight,
            fraction: PipSize::Large.fraction(),
        }));
        println!("Autotest de PiP: círculo grande abajo a la derecha, frame sintético.");
    }
    engine.start(&config)?;
    println!(
        "Grabando {:?} -> {}",
        config.target,
        config.output.display()
    );

    let started = Instant::now();
    let total = Duration::from_secs(a.duration);
    let mut paused = false;

    while started.elapsed() < total {
        let t = started.elapsed().as_secs();
        if let Some(at) = a.pause_at {
            if !paused && a.pause_for > 0 && t >= at && t < at + a.pause_for {
                engine.pause()?;
                paused = true;
                println!("  [{t}s] pausa");
            } else if paused && t >= at + a.pause_for {
                engine.resume()?;
                paused = false;
                println!("  [{t}s] reanuda");
            }
        }
        sleep(Duration::from_millis(100));
    }
    if paused {
        engine.resume()?;
    }

    let path = engine.stop()?;
    println!("Listo: {}", path.display());
    if let Some(cam) = live_camera {
        let shared = cam.shared();
        let dims = shared.with_latest(|f| (f.width, f.height));
        println!("  frames recibidos de la cámara: {}", shared.frames());
        if let Some((w, h)) = dims {
            println!("  resolución de la cámara: {w}x{h}");
        }
    }

    if let Some(s) = engine.last_stats() {
        println!(
            "  frames de video: {}  audio: {}  mic: {}  descartados: {} (de audio: {})  duración: {:.2}s",
            s.video_frames,
            s.audio_buffers,
            s.mic_buffers,
            s.dropped,
            s.audio_dropped,
            s.duration.as_secs_f64()
        );
    }
    Ok(())
}
