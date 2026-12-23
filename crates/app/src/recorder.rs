//! Hilo dedicado al motor de grabación.
//!
//! Por qué un hilo aparte: `MacEngine` bloquea esperando respuestas de macOS
//! (arrancar el stream, cerrar el archivo: hasta varios segundos) y contiene
//! objetos Objective-C que no son `Send`. Lo creamos DENTRO del hilo y la UI
//! solo le manda comandos y lee eventos por canales: la interfaz nunca se traba.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use grabalo_core::pip::{PipCorner, PipShape};
use grabalo_core::ports::{CaptureTarget, RecordingConfig, RecordingEngine};
use grabalo_core::session::State;
use grabalo_macos::camera::{self, Camera, CameraInfo, SharedCamera, WebcamFeed};
use grabalo_macos::content::{self, DisplayInfo, WindowInfo};
use grabalo_macos::engine::MacEngine;
use grabalo_macos::microphones::{self, MicInfo};
use grabalo_macos::writer::Stats;

pub enum Cmd {
    /// Si `use_main_display` es true, se reemplaza el target por el display principal.
    Start {
        config: RecordingConfig,
        use_main_display: bool,
    },
    Pause,
    Resume,
    Stop,
    /// Consulta los displays. La primera vez puede disparar el permiso de pantalla.
    ListDisplays,
    /// Consulta las ventanas grabables.
    ListWindows,
    /// Consulta las cámaras conectadas.
    ListCameras,
    ListMicrophones,
    /// Enciende (o reconfigura) la webcam; `None` la apaga. Si hace falta pedir
    /// el permiso, este comando espera la respuesta del usuario.
    SetWebcam(Option<WebcamConfig>),
}

/// Cómo se dibuja la webcam y cuál usar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebcamConfig {
    pub device_id: Option<String>,
    pub shape: PipShape,
    pub corner: PipCorner,
    /// Tamaño del PiP en % del lado corto del video.
    pub size_percent: u8,
}

#[derive(Debug)]
pub enum Event {
    Displays(Vec<DisplayInfo>),
    Windows(Vec<WindowInfo>),
    Started,
    Paused,
    Resumed,
    Stopped {
        path: PathBuf,
        stats: Option<Stats>,
    },
    /// El stream se cortó solo (ventana cerrada, display desconectado…). El
    /// archivo se cerró con lo grabado hasta ese momento.
    Interrupted {
        path: PathBuf,
        stats: Option<Stats>,
        reason: String,
    },
    Failed(Failure),
    Cameras(Vec<CameraInfo>),
    Microphones(Vec<MicInfo>),
    /// La webcam está encendida. `visible` se puede cambiar en plena grabación.
    CameraReady {
        shared: Arc<SharedCamera>,
        visible: Arc<AtomicBool>,
    },
    CameraOff,
    CameraFailed(String),
}

/// Por qué falló algo del grabador. Los casos propios de la app no llevan texto:
/// la interfaz lo pone en el idioma elegido. `Other` trae el mensaje del sistema
/// tal cual.
#[derive(Debug, Clone)]
pub enum Failure {
    NoDisplay,
    CreateDir { dir: String, err: String },
    Other(String),
}

pub struct Recorder {
    tx: Sender<Cmd>,
    pub events: Receiver<Event>,
    elapsed_ms: Arc<AtomicU64>,
}

impl Recorder {
    /// `wake` se llama cada vez que hay algo nuevo para mostrar (repintar la UI).
    pub fn spawn(wake: impl Fn() + Send + 'static) -> Self {
        let (tx, cmd_rx) = mpsc::channel::<Cmd>();
        let (ev_tx, events) = mpsc::channel::<Event>();
        let elapsed_ms = Arc::new(AtomicU64::new(0));
        let elapsed = Arc::clone(&elapsed_ms);

        thread::Builder::new()
            .name("recorder".into())
            .spawn(move || run(cmd_rx, ev_tx, elapsed, wake))
            .expect("no se pudo crear el hilo del recorder");

        Self {
            tx,
            events,
            elapsed_ms,
        }
    }

    pub fn send(&self, cmd: Cmd) {
        // Si el hilo murió, no hay nada que hacer: la UI se enterará por falta de eventos.
        let _ = self.tx.send(cmd);
    }

    /// Tiempo grabado hasta ahora, sin contar pausas.
    pub fn elapsed(&self) -> Duration {
        Duration::from_millis(self.elapsed_ms.load(Ordering::Relaxed))
    }
}

fn run(cmd_rx: Receiver<Cmd>, ev_tx: Sender<Event>, elapsed: Arc<AtomicU64>, wake: impl Fn()) {
    let mut engine = MacEngine::new();
    let mut webcam = WebcamState::default();

    loop {
        match cmd_rx.recv_timeout(Duration::from_millis(250)) {
            Ok(cmd) => {
                let event = handle(&mut engine, &mut webcam, cmd);
                elapsed.store(engine.elapsed().as_millis() as u64, Ordering::Relaxed);
                let _ = ev_tx.send(event);
                wake();
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Some(reason) = engine.take_interruption() {
                    tracing::warn!("el stream se interrumpió solo: {reason}");
                    let event = match engine.stop() {
                        Ok(path) => Event::Interrupted {
                            path,
                            stats: engine.last_stats(),
                            reason,
                        },
                        Err(e) => Event::Failed(Failure::Other(format!("{reason} ({e})"))),
                    };
                    let _ = ev_tx.send(event);
                    wake();
                    continue;
                }
                if engine.state() == State::Recording {
                    elapsed.store(engine.elapsed().as_millis() as u64, Ordering::Relaxed);
                    wake(); // refresca el cronómetro
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                // La UI se cerró: no dejamos un archivo a medias.
                if engine.state().is_capturing() {
                    let _ = engine.stop();
                }
                return;
            }
        }
    }
}

fn handle(engine: &mut MacEngine, webcam: &mut WebcamState, cmd: Cmd) -> Event {
    match cmd {
        Cmd::ListCameras => Event::Cameras(camera::list_cameras()),
        Cmd::ListMicrophones => Event::Microphones(microphones::list_microphones()),
        Cmd::SetWebcam(config) => webcam.apply(engine, config),
        Cmd::ListWindows => match content::list_windows() {
            Ok(windows) => {
                tracing::info!(
                    windows = windows.len(),
                    screen_permission = grabalo_macos::permissions::screen_recording_granted(),
                    "ventanas listadas"
                );
                Event::Windows(windows)
            }
            Err(e) => {
                tracing::warn!("no se pudieron listar las ventanas: {e}");
                Event::Failed(Failure::Other(e.to_string()))
            }
        },
        Cmd::ListDisplays => match content::list_displays() {
            Ok(displays) => {
                tracing::info!(
                    displays = displays.len(),
                    screen_permission = grabalo_macos::permissions::screen_recording_granted(),
                    "displays listados"
                );
                Event::Displays(displays)
            }
            Err(e) => Event::Failed(Failure::Other(e.to_string())),
        },
        Cmd::Start {
            mut config,
            use_main_display,
        } => {
            if use_main_display {
                match content::list_displays() {
                    Ok(displays) => match displays.first() {
                        Some(d) => config.target = CaptureTarget::Display { id: d.id },
                        None => return Event::Failed(Failure::NoDisplay),
                    },
                    Err(e) => return Event::Failed(Failure::Other(e.to_string())),
                }
            }
            if let Some(dir) = config.output.parent() {
                if let Err(e) = std::fs::create_dir_all(dir) {
                    return Event::Failed(Failure::CreateDir {
                        dir: dir.display().to_string(),
                        err: e.to_string(),
                    });
                }
            }
            webcam.wait_first_frame(Duration::from_millis(2000));
            tracing::info!(
                target = ?config.target,
                system_audio = config.capture_system_audio,
                microphone = config.capture_microphone,
                "start solicitado"
            );
            match engine.start(&config) {
                Ok(()) => {
                    tracing::info!("start OK");
                    Event::Started
                }
                Err(e) => {
                    tracing::warn!("start falló: {e}");
                    Event::Failed(Failure::Other(e.to_string()))
                }
            }
        }
        Cmd::Pause => match engine.pause() {
            Ok(()) => Event::Paused,
            Err(e) => Event::Failed(Failure::Other(e.to_string())),
        },
        Cmd::Resume => match engine.resume() {
            Ok(()) => Event::Resumed,
            Err(e) => Event::Failed(Failure::Other(e.to_string())),
        },
        Cmd::Stop => {
            tracing::info!(state = ?engine.state(), "stop solicitado");
            match engine.stop() {
                Ok(path) => Event::Stopped {
                    path,
                    stats: engine.last_stats(),
                },
                Err(e) => Event::Failed(Failure::Other(e.to_string())),
            }
        }
    }
}

/// La cámara vive en este hilo porque sus objetos de AVFoundation no son `Send`.
struct WebcamState {
    camera: Option<Camera>,
    device_id: Option<String>,
    /// Compartida con la UI: el atajo la cambia sin pasar por este hilo.
    visible: Arc<AtomicBool>,
}

impl Default for WebcamState {
    fn default() -> Self {
        Self {
            camera: None,
            device_id: None,
            visible: Arc::new(AtomicBool::new(true)),
        }
    }
}

impl WebcamState {
    /// Espera el primer frame de la cámara (hasta `max`). La cámara tarda ~1 s en
    /// entregar el primero; sin esperar, el PiP faltaría al comienzo del video.
    fn wait_first_frame(&self, max: Duration) {
        let Some(camera) = &self.camera else { return };
        let shared = camera.shared();
        let start = std::time::Instant::now();
        while shared.frames() == 0 && start.elapsed() < max {
            std::thread::sleep(Duration::from_millis(25));
        }
        tracing::info!(
            waited_ms = start.elapsed().as_millis() as u64,
            got_frame = shared.frames() > 0,
            "espera del primer frame de la cámara"
        );
    }

    fn apply(&mut self, engine: &mut MacEngine, config: Option<WebcamConfig>) -> Event {
        let Some(config) = config else {
            self.camera = None; // soltar la sesión apaga la cámara
            engine.set_webcam(None);
            return Event::CameraOff;
        };

        // Solo se reinicia la cámara si hace falta: cambiar forma o esquina no la apaga.
        if self.camera.is_none() || self.device_id != config.device_id {
            self.camera = None;
            // Sesión nueva: el PiP arranca visible aunque la anterior se haya
            // terminado con la webcam oculta desde el atajo.
            self.visible
                .store(true, std::sync::atomic::Ordering::Relaxed);
            match Camera::start(config.device_id.as_deref()) {
                Ok(camera) => {
                    self.camera = Some(camera);
                    self.device_id = config.device_id.clone();
                }
                Err(e) => {
                    engine.set_webcam(None);
                    return Event::CameraFailed(e.to_string());
                }
            }
        }
        let Some(camera) = &self.camera else {
            return Event::CameraOff;
        };
        let shared = camera.shared();
        engine.set_webcam(Some(WebcamFeed {
            camera: Arc::clone(&shared),
            visible: Arc::clone(&self.visible),
            shape: config.shape,
            corner: config.corner,
            fraction: f64::from(config.size_percent) / 100.0,
        }));
        Event::CameraReady {
            shared,
            visible: Arc::clone(&self.visible),
        }
    }
}
