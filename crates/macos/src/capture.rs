//! Wrapper de `SCStream`: configura la captura y entrega los sample buffers
//! a un handler en una cola serial (los callbacks nunca se solapan).

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, AnyThread, DefinedClass};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol, NSString};
use objc2_screen_capture_kit::{
    SCContentFilter, SCRunningApplication, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamDelegate, SCStreamOutput, SCStreamOutputType,
};

use crate::content::{find_display, find_window, shareable_content};
use crate::error::{describe, Error};

const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

/// Tipo de muestra que llega del stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleKind {
    Video,
    SystemAudio,
    Microphone,
}

/// Región a capturar, en puntos lógicos relativos al display.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Qué se graba.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Source {
    /// Un display completo, o solo una región (`area`, relativa al display).
    Display { id: u32, area: Option<SourceRect> },
    /// Una ventana puntual, aunque otras se le pongan encima.
    Window { id: u32 },
}

#[derive(Debug, Clone)]
pub struct CaptureSettings {
    pub source: Source,
    pub fps: u32,
    pub show_cursor: bool,
    pub system_audio: bool,
    pub microphone: bool,
    /// ID del micrófono; `None` = el predeterminado del sistema.
    pub microphone_device: Option<String>,
}

pub type SampleHandler = Box<dyn Fn(SampleKind, &CMSampleBuffer) + Send + Sync>;
/// Se llama (en un hilo de SCK) si el stream se corta solo: la ventana grabada
/// se cerró, se desconectó el display, el sistema revocó el permiso, etc.
pub type StopHandler = Box<dyn Fn(String) + Send + Sync>;

struct OutputIvars {
    handler: SampleHandler,
}

define_class!(
    // SAFETY: NSObject no tiene requisitos de subclase; no implementamos Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = AnyThread]
    #[name = "GrabaloSampleOutput"]
    #[ivars = OutputIvars]
    struct SampleOutput;

    unsafe impl NSObjectProtocol for SampleOutput {}

    unsafe impl SCStreamOutput for SampleOutput {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn stream_did_output_sample_buffer(
            &self,
            _stream: &SCStream,
            sample_buffer: &CMSampleBuffer,
            kind: SCStreamOutputType,
        ) {
            let kind = match kind {
                SCStreamOutputType::Screen => SampleKind::Video,
                SCStreamOutputType::Audio => SampleKind::SystemAudio,
                SCStreamOutputType::Microphone => SampleKind::Microphone,
                _ => return,
            };
            (self.ivars().handler)(kind, sample_buffer);
        }
    }
);

struct DelegateIvars {
    on_stop: StopHandler,
}

define_class!(
    // SAFETY: NSObject no tiene requisitos de subclase; no implementamos Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = AnyThread]
    #[name = "GrabaloStreamDelegate"]
    #[ivars = DelegateIvars]
    struct StreamDelegate;

    unsafe impl NSObjectProtocol for StreamDelegate {}

    unsafe impl SCStreamDelegate for StreamDelegate {
        #[unsafe(method(stream:didStopWithError:))]
        unsafe fn stream_did_stop_with_error(&self, _stream: &SCStream, error: &NSError) {
            (self.ivars().on_stop)(describe(error));
        }
    }
);

impl StreamDelegate {
    fn new(on_stop: StopHandler) -> Retained<Self> {
        let this = Self::alloc().set_ivars(DelegateIvars { on_stop });
        // SAFETY: init de NSObject.
        unsafe { msg_send![super(this), init] }
    }
}

impl SampleOutput {
    fn new(handler: SampleHandler) -> Retained<Self> {
        let this = Self::alloc().set_ivars(OutputIvars { handler });
        // SAFETY: init de NSObject.
        unsafe { msg_send![super(this), init] }
    }
}

/// Stream de captura activo. Al hacer `stop()` (o al soltarlo) se detiene.
pub struct Capture {
    stream: Retained<SCStream>,
    // Se mantienen vivos mientras dure el stream.
    _output: Retained<SampleOutput>,
    // SCStream guarda el delegate SIN retenerlo: si lo soltamos, se cuelga.
    _delegate: Retained<StreamDelegate>,
    _queue: DispatchRetained<DispatchQueue>,
    /// Tamaño de salida en píxeles.
    pub pixel_width: usize,
    pub pixel_height: usize,
}

/// Captura ya configurada pero todavía sin arrancar.
///
/// Existe para conocer el tamaño de salida en píxeles ANTES de que lleguen
/// frames: el writer necesita ese tamaño para crear el track de video.
pub struct Prepared {
    settings: CaptureSettings,
    filter: Retained<SCContentFilter>,
    config: Retained<SCStreamConfiguration>,
    pub pixel_width: usize,
    pub pixel_height: usize,
}

impl Capture {
    pub fn prepare(settings: &CaptureSettings) -> Result<Prepared, Error> {
        if !crate::permissions::screen_recording_granted() {
            // Dispara el diálogo del sistema para que el usuario pueda otorgarlo.
            crate::permissions::request_screen_recording();
            return Err(Error::Permission("grabación de pantalla"));
        }
        if !(1..=120).contains(&settings.fps) {
            return Err(Error::Config("fps debe estar entre 1 y 120"));
        }
        // Sin este pedido macOS no muestra el diálogo y SCK falla con un error
        // de TCC que parece de pantalla. Lo resolvemos ANTES de crear el stream.
        if settings.microphone && !crate::permissions::request_microphone() {
            return Err(Error::Permission("micrófono"));
        }

        let content = shareable_content()?;

        // Filtro + tamaño lógico (en puntos) de lo que vamos a grabar.
        // SAFETY: alloc + init con objetos válidos recién obtenidos de SCK.
        let (filter, logical_w, logical_h) = unsafe {
            match &settings.source {
                Source::Display { id, area } => {
                    let display = find_display(&content, *id)?;
                    // Excluimos TODA esta app (no ventana por ventana): así el panel,
                    // el selector y cualquier ventana futura quedan fuera del video.
                    let filter =
                        SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                            SCContentFilter::alloc(),
                            &display,
                            &own_applications(&content),
                            &NSArray::new(),
                        );
                    let (w, h) = match area {
                        Some(a) => (a.width, a.height),
                        None => (display.width() as f64, display.height() as f64),
                    };
                    (filter, w, h)
                }
                Source::Window { id } => {
                    let window = find_window(&content, *id)?;
                    let filter = SCContentFilter::initWithDesktopIndependentWindow(
                        SCContentFilter::alloc(),
                        &window,
                    );
                    let frame = window.frame();
                    (filter, frame.size.width, frame.size.height)
                }
            }
        };

        // SAFETY: setters sobre objetos recién creados.
        let (config, pixel_width, pixel_height) = unsafe {
            let scale = scale_of(&filter);
            let config = SCStreamConfiguration::new();

            // Pixeles reales = puntos * escala (Retina). H.264/HEVC exigen par.
            let pw = even((logical_w * scale).round() as usize);
            let ph = even((logical_h * scale).round() as usize);

            config.setWidth(pw);
            config.setHeight(ph);
            config.setMinimumFrameInterval(CMTime::new(1, settings.fps as i32));
            config.setPixelFormat(u32::from_be_bytes(*b"BGRA"));
            config.setShowsCursor(settings.show_cursor);
            config.setQueueDepth(6);

            match &settings.source {
                Source::Display { area: Some(a), .. } => config.setSourceRect(CGRect::new(
                    CGPoint::new(a.x, a.y),
                    CGSize::new(a.width, a.height),
                )),
                // Sin sombra, el tamaño del video coincide con el de la ventana.
                Source::Window { .. } => config.setIgnoreShadowsSingleWindow(true),
                Source::Display { area: None, .. } => {}
            }
            if settings.system_audio {
                config.setCapturesAudio(true);
                config.setSampleRate(48_000);
                config.setChannelCount(2);
                config.setExcludesCurrentProcessAudio(true);
            }
            if settings.microphone {
                config.setCaptureMicrophone(true);
                if let Some(id) = &settings.microphone_device {
                    config.setMicrophoneCaptureDeviceID(Some(&NSString::from_str(id)));
                }
            }
            (config, pw, ph)
        };

        Ok(Prepared {
            settings: settings.clone(),
            filter,
            config,
            pixel_width,
            pixel_height,
        })
    }

    pub fn stop(&self) -> Result<(), Error> {
        wait_completion("stopCapture", |done| unsafe {
            self.stream.stopCaptureWithCompletionHandler(Some(done));
        })
    }
}

impl Prepared {
    pub fn start(self, handler: SampleHandler, on_stop: StopHandler) -> Result<Capture, Error> {
        let Prepared {
            settings,
            filter,
            config,
            pixel_width,
            pixel_height,
        } = self;

        let delegate = StreamDelegate::new(on_stop);
        let delegate_proto = ProtocolObject::from_ref(&*delegate);

        // SAFETY: alloc + init con argumentos válidos; `delegate` queda en `Capture`.
        let stream = unsafe {
            SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter,
                &config,
                Some(delegate_proto),
            )
        };

        let queue = DispatchQueue::new("dev.grabalo.samples", DispatchQueueAttr::SERIAL);
        let output = SampleOutput::new(handler);
        let proto = ProtocolObject::from_ref(&*output);

        let add = |kind| {
            // SAFETY: `output` y `queue` viven más que el stream (los guardamos en Self).
            unsafe {
                stream.addStreamOutput_type_sampleHandlerQueue_error(proto, kind, Some(&queue))
            }
            .map_err(|e| Error::Sck(describe(&e)))
        };
        add(SCStreamOutputType::Screen)?;
        if settings.system_audio {
            add(SCStreamOutputType::Audio)?;
        }
        if settings.microphone {
            add(SCStreamOutputType::Microphone)?;
        }

        wait_completion("startCapture", |done| unsafe {
            stream.startCaptureWithCompletionHandler(Some(done));
        })?;

        Ok(Capture {
            stream,
            _output: output,
            _delegate: delegate,
            _queue: queue,
            pixel_width,
            pixel_height,
        })
    }
}

/// Factor de escala puntos→píxeles de lo que describe el filtro (2.0 en Retina).
///
/// SAFETY: `filter` debe ser un SCContentFilter válido.
unsafe fn scale_of(filter: &SCContentFilter) -> f64 {
    let info = unsafe { objc2_screen_capture_kit::SCShareableContent::infoForFilter(filter) };
    f64::from(unsafe { info.pointPixelScale() })
}

/// Las aplicaciones de ESTE proceso, para excluirlas de la captura.
/// Vacío si el proceso no tiene ventanas (la CLI): en ese caso no hay nada que excluir.
fn own_applications(content: &SCShareableContent) -> Retained<NSArray<SCRunningApplication>> {
    let pid = std::process::id() as i32;
    // SAFETY: getters sobre objetos inmutables devueltos por SCK.
    let apps: Vec<Retained<SCRunningApplication>> = unsafe { content.applications() }
        .iter()
        .filter(|a| unsafe { a.processID() } == pid)
        .collect();
    NSArray::from_retained_slice(&apps)
}

fn even(n: usize) -> usize {
    n.max(2) & !1
}

/// Ejecuta una operación asíncrona de SCK con completion handler y espera.
fn wait_completion(
    what: &'static str,
    run: impl FnOnce(&block2::DynBlock<dyn Fn(*mut NSError)>),
) -> Result<(), Error> {
    let (tx, rx) = mpsc::channel::<Option<String>>();
    let block = RcBlock::new(move |err: *mut NSError| {
        // SAFETY: puntero válido o nulo durante la llamada.
        let msg = unsafe { err.as_ref() }.map(describe);
        let _ = tx.send(msg);
    });
    run(&block);
    match rx.recv_timeout(REPLY_TIMEOUT) {
        Ok(None) => Ok(()),
        Ok(Some(msg)) => Err(Error::Sck(msg)),
        Err(_) => Err(Error::Timeout(what)),
    }
}

#[cfg(test)]
mod tests {
    use super::even;

    #[test]
    fn even_rounds_down_to_even_and_never_below_two() {
        assert_eq!(even(1920), 1920);
        assert_eq!(even(1921), 1920);
        assert_eq!(even(0), 2);
        assert_eq!(even(1), 2);
    }
}
