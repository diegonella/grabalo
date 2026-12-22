//! Hilo dedicado al motor de grabación.
//!
//! Por qué un hilo aparte: `MacEngine` bloquea esperando respuestas de macOS
//! (arrancar el stream, cerrar el archivo: hasta varios segundos) y contiene
//! objetos Objective-C que no son `Send`. Lo creamos DENTRO del hilo y la UI
//! solo le manda comandos y lee eventos por canales: la interfaz nunca se traba.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use grabalo_core::ports::{CaptureTarget, RecordingConfig, RecordingEngine};
use grabalo_core::session::State;
use grabalo_macos::content::{self, DisplayInfo, WindowInfo};
use grabalo_macos::engine::MacEngine;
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
    Failed(String),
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

    loop {
        match cmd_rx.recv_timeout(Duration::from_millis(250)) {
            Ok(cmd) => {
                let event = handle(&mut engine, cmd);
                elapsed.store(engine.elapsed().as_millis() as u64, Ordering::Relaxed);
                let _ = ev_tx.send(event);
                wake();
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Some(reason) = engine.take_interruption() {
                    let event = match engine.stop() {
                        Ok(path) => Event::Interrupted {
                            path,
                            stats: engine.last_stats(),
                            reason,
                        },
                        Err(e) => Event::Failed(format!("{reason} ({e})")),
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

fn handle(engine: &mut MacEngine, cmd: Cmd) -> Event {
    match cmd {
        Cmd::ListWindows => match content::list_windows() {
            Ok(windows) => Event::Windows(windows),
            Err(e) => Event::Failed(e.to_string()),
        },
        Cmd::ListDisplays => match content::list_displays() {
            Ok(displays) => Event::Displays(displays),
            Err(e) => Event::Failed(e.to_string()),
        },
        Cmd::Start {
            mut config,
            use_main_display,
        } => {
            if use_main_display {
                match content::list_displays() {
                    Ok(displays) => match displays.first() {
                        Some(d) => config.target = CaptureTarget::Display { id: d.id },
                        None => return Event::Failed("no se encontró ningún display".into()),
                    },
                    Err(e) => return Event::Failed(e.to_string()),
                }
            }
            if let Some(dir) = config.output.parent() {
                if let Err(e) = std::fs::create_dir_all(dir) {
                    return Event::Failed(format!("no se pudo crear {}: {e}", dir.display()));
                }
            }
            match engine.start(&config) {
                Ok(()) => Event::Started,
                Err(e) => Event::Failed(e.to_string()),
            }
        }
        Cmd::Pause => match engine.pause() {
            Ok(()) => Event::Paused,
            Err(e) => Event::Failed(e.to_string()),
        },
        Cmd::Resume => match engine.resume() {
            Ok(()) => Event::Resumed,
            Err(e) => Event::Failed(e.to_string()),
        },
        Cmd::Stop => match engine.stop() {
            Ok(path) => Event::Stopped {
                path,
                stats: engine.last_stats(),
            },
            Err(e) => Event::Failed(e.to_string()),
        },
    }
}
