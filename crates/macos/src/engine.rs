//! Motor de grabación para macOS: implementa el puerto `RecordingEngine`
//! del dominio uniendo `Capture` (SCK) con `MediaWriter` (AVAssetWriter).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use grabalo_core::ports::{CaptureTarget, EngineError, RecordingConfig, RecordingEngine};
use grabalo_core::session::{Command, State};

use crate::camera::WebcamFeed;
use crate::capture::{Capture, CaptureSettings, SampleKind, Source, SourceRect};
use crate::writer::{host_now, MediaWriter, Stats, WriterConfig};

struct Active {
    capture: Capture,
    writer: Arc<MediaWriter>,
    path: PathBuf,
}

#[derive(Default)]
pub struct MacEngine {
    state: Option<State>,
    active: Option<Active>,
    last_stats: Option<Stats>,
    /// Motivo por el que el stream se cortó solo (lo escribe el hilo de SCK).
    interruption: Arc<Mutex<Option<String>>>,
    webcam: Option<WebcamFeed>,
    /// Ya se informó una interrupción: `stop()` debe tolerar que el stream esté muerto.
    was_interrupted: bool,
}

impl MacEngine {
    pub fn new() -> Self {
        Self {
            state: Some(State::Idle),
            ..Self::default()
        }
    }

    pub fn state(&self) -> State {
        self.state.unwrap_or(State::Idle)
    }

    /// Duración grabada hasta ahora, sin contar pausas.
    pub fn elapsed(&self) -> Duration {
        self.active
            .as_ref()
            .map(|a| a.writer.elapsed())
            .unwrap_or_default()
    }

    /// Webcam a dibujar sobre el video en las próximas grabaciones (`None` = sin webcam).
    pub fn set_webcam(&mut self, feed: Option<WebcamFeed>) {
        self.webcam = feed;
    }

    /// Si el stream se cortó por su cuenta (ventana cerrada, display desconectado…),
    /// devuelve el motivo UNA vez. El que llama debería hacer `stop()` para cerrar el
    /// archivo con lo grabado hasta ese momento.
    pub fn take_interruption(&mut self) -> Option<String> {
        if !self.state().is_capturing() {
            return None;
        }
        let reason = self.interruption.lock().unwrap().take();
        if reason.is_some() {
            self.was_interrupted = true;
        }
        reason
    }

    /// Estadísticas de la última grabación terminada.
    pub fn last_stats(&self) -> Option<Stats> {
        self.last_stats
    }

    /// Valida la transición con la state machine del dominio y la aplica.
    fn transition(&mut self, command: Command) -> Result<(), EngineError> {
        let next = self
            .state()
            .apply(command)
            .map_err(|e| EngineError::Platform(e.to_string()))?;
        self.state = Some(next);
        Ok(())
    }
}

impl RecordingEngine for MacEngine {
    fn start(&mut self, config: &RecordingConfig) -> Result<(), EngineError> {
        config.validate()?;
        // Validamos la transición ANTES de tocar el sistema.
        self.state()
            .apply(Command::Start { countdown_secs: 0 })
            .map_err(|e| EngineError::Platform(e.to_string()))?;

        let source = match config.target {
            CaptureTarget::Display { id } => Source::Display { id, area: None },
            CaptureTarget::Area { display_id, rect } => Source::Display {
                id: display_id,
                area: Some(SourceRect {
                    x: rect.x,
                    y: rect.y,
                    width: rect.width,
                    height: rect.height,
                }),
            },
            CaptureTarget::Window { id } => Source::Window { id },
        };

        let settings = CaptureSettings {
            source,
            fps: config.fps,
            show_cursor: config.show_cursor,
            system_audio: config.capture_system_audio,
            microphone: config.capture_microphone,
            microphone_device: config.microphone_device.clone(),
        };

        let prepared = crate::capture::Capture::prepare(&settings)?;
        let writer = Arc::new(MediaWriter::create(
            &WriterConfig {
                path: config.output.clone(),
                container: config.container,
                codec: config.codec,
                width: prepared.pixel_width,
                height: prepared.pixel_height,
                fps: config.fps,
                system_audio: config.capture_system_audio,
                microphone: config.capture_microphone,
            },
            host_now(),
        )?);

        let sink = Arc::clone(&writer);
        *self.interruption.lock().unwrap() = None;
        let interruption = Arc::clone(&self.interruption);
        let on_stop = Box::new(move |reason: String| {
            *interruption.lock().unwrap() = Some(reason);
        });
        let webcam = self.webcam.clone();
        let handler = Box::new(move |kind: SampleKind, buf: &_| {
            // El PiP se dibuja sobre el frame de pantalla ANTES de escribirlo.
            if kind == SampleKind::Video {
                if let Some(feed) = &webcam {
                    feed.composite(buf);
                }
            }
            sink.handle(kind, buf);
        });
        let capture = match prepared.start(handler, on_stop) {
            Ok(c) => c,
            Err(e) => {
                writer.cancel();
                let _ = std::fs::remove_file(&config.output);
                return Err(e.into());
            }
        };

        self.active = Some(Active {
            capture,
            writer,
            path: config.output.clone(),
        });
        self.state = Some(State::Recording);
        Ok(())
    }

    fn pause(&mut self) -> Result<(), EngineError> {
        self.transition(Command::Pause)?;
        if let Some(a) = &self.active {
            a.writer.pause();
        }
        Ok(())
    }

    fn resume(&mut self) -> Result<(), EngineError> {
        self.transition(Command::Resume)?;
        if let Some(a) = &self.active {
            a.writer.resume();
        }
        Ok(())
    }

    fn stop(&mut self) -> Result<PathBuf, EngineError> {
        self.transition(Command::Stop)?;
        let active = self
            .active
            .take()
            .ok_or_else(|| EngineError::Platform("no hay grabación activa".into()))?;

        // Si el stream ya se había cortado solo, frenarlo de nuevo falla: es esperable
        // y NO debe impedir cerrar el archivo con lo que sí se grabó.
        let interrupted = std::mem::take(&mut self.was_interrupted)
            || self.interruption.lock().unwrap().take().is_some();

        // Primero frenamos el stream (ya no llegan buffers) y después cerramos el archivo.
        let stopped = active.capture.stop();
        let finished = active.writer.finish();

        self.state = Some(State::Idle);
        if !interrupted {
            stopped?;
        }
        self.last_stats = Some(finished?);
        Ok(active.path)
    }
}
