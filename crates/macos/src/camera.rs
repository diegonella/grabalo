//! Captura de la webcam con `AVCaptureSession`.
//!
//! Cada frame BGRA se copia a una memoria compartida (`SharedCamera`) de la que
//! leen dos consumidores: el compositor del PiP (en el hilo de captura de
//! pantalla) y la vista previa de la interfaz. Copiar (≈3.6 MB a 720p) en vez
//! de retener el buffer evita frenar a la cámara: AVFoundation reutiliza esos
//! buffers y descarta frames si los retenemos demasiado.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use dispatch2::{DispatchQueue, DispatchRetained};
use grabalo_core::compose::{blit_pip, FrameMut, FrameRef};
use grabalo_core::pip::{pip_rect_fraction, PipCorner, PipShape};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass};
use objc2_av_foundation::{
    AVCaptureConnection, AVCaptureDevice, AVCaptureDeviceDiscoverySession, AVCaptureDeviceInput,
    AVCaptureDevicePosition, AVCaptureDeviceTypeBuiltInWideAngleCamera,
    AVCaptureDeviceTypeContinuityCamera, AVCaptureDeviceTypeExternal, AVCaptureOutput,
    AVCaptureSession, AVCaptureVideoDataOutput, AVCaptureVideoDataOutputSampleBufferDelegate,
    AVMediaTypeVideo,
};
use objc2_core_media::CMSampleBuffer;
use objc2_core_video::{kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_32BGRA};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSString};

use crate::error::{describe, Error};
use crate::permissions::{self, MediaAccess};
use crate::pixels::{with_bgra, Access};

/// Una cámara disponible en el sistema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraInfo {
    pub id: String,
    pub name: String,
}

/// Cámaras conectadas (integrada, externas USB y Continuity Camera del iPhone).
pub fn list_cameras() -> Vec<CameraInfo> {
    // SAFETY: constantes del sistema y un getter sobre un objeto recién creado.
    unsafe {
        let types = NSArray::from_slice(&[
            AVCaptureDeviceTypeBuiltInWideAngleCamera,
            AVCaptureDeviceTypeExternal,
            AVCaptureDeviceTypeContinuityCamera,
        ]);
        let session =
            AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
                &types,
                AVMediaTypeVideo,
                AVCaptureDevicePosition::Unspecified,
            );
        session
            .devices()
            .iter()
            .map(|d| CameraInfo {
                id: d.uniqueID().to_string(),
                name: d.localizedName().to_string(),
            })
            .collect()
    }
}

/// Un frame BGRA ya copiado, con su número de secuencia.
#[derive(Debug, Clone, Default)]
pub struct CameraFrame {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub seq: u64,
}

impl CameraFrame {
    pub fn as_ref(&self) -> FrameRef<'_> {
        FrameRef {
            data: &self.data,
            width: self.width,
            height: self.height,
            stride: self.stride,
        }
    }
}

/// Último frame de la cámara, compartido entre hilos.
#[derive(Debug, Default)]
pub struct SharedCamera {
    latest: Mutex<Option<CameraFrame>>,
    seq: AtomicU64,
}

impl SharedCamera {
    /// Frames recibidos desde que arrancó la cámara.
    pub fn frames(&self) -> u64 {
        self.seq.load(Ordering::Relaxed)
    }

    /// Ejecuta `f` con el último frame, si ya llegó alguno. El lock se mantiene
    /// mientras dura `f`: hay que ser breve.
    pub fn with_latest<R>(&self, f: impl FnOnce(&CameraFrame) -> R) -> Option<R> {
        let guard = self.latest.lock().ok()?;
        guard.as_ref().map(f)
    }

    fn store(&self, data: &[u8], width: u32, height: u32, stride: usize) {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed) + 1;
        let Ok(mut guard) = self.latest.lock() else {
            return;
        };
        // Reusamos la asignación anterior: a 30 fps evita 30 malloc/free de 3.6 MB por segundo.
        let frame = guard.get_or_insert_with(CameraFrame::default);
        frame.data.clear();
        frame.data.extend_from_slice(data);
        frame.width = width;
        frame.height = height;
        frame.stride = stride;
        frame.seq = seq;
    }

    /// Publica un frame sintético reconocible (cuatro cuadrantes de colores).
    /// Sirve para probar de punta a punta la composición y la escritura sin
    /// encender una cámara ni pedir permisos.
    pub fn push_synthetic_frame(&self, width: u32, height: u32) {
        let stride = width as usize * 4;
        let mut data = vec![0u8; stride * height as usize];
        for y in 0..height {
            for x in 0..width {
                // BGRA: rojo, verde, azul y amarillo por cuadrante.
                let px: [u8; 4] = match (x < width / 2, y < height / 2) {
                    (true, true) => [0, 0, 255, 255],
                    (false, true) => [0, 255, 0, 255],
                    (true, false) => [255, 0, 0, 255],
                    (false, false) => [0, 255, 255, 255],
                };
                let i = y as usize * stride + x as usize * 4;
                data[i..i + 4].copy_from_slice(&px);
            }
        }
        self.store(&data, width, height, stride);
    }

    fn clear(&self) {
        if let Ok(mut guard) = self.latest.lock() {
            *guard = None;
        }
    }
}

struct OutputIvars {
    shared: Arc<SharedCamera>,
}

define_class!(
    // SAFETY: NSObject no tiene requisitos de subclase; no implementamos Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = AnyThread]
    #[name = "GrabaloCameraOutput"]
    #[ivars = OutputIvars]
    struct CameraOutput;

    unsafe impl NSObjectProtocol for CameraOutput {}

    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for CameraOutput {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        unsafe fn capture_output_did_output(
            &self,
            _output: &AVCaptureOutput,
            sample_buffer: &CMSampleBuffer,
            _connection: &AVCaptureConnection,
        ) {
            let shared = &self.ivars().shared;
            with_bgra(sample_buffer, Access::ReadOnly, |bytes, layout| {
                shared.store(bytes, layout.width, layout.height, layout.stride);
            });
        }
    }
);

impl CameraOutput {
    fn new(shared: Arc<SharedCamera>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(OutputIvars { shared });
        // SAFETY: init de NSObject.
        unsafe { msg_send![super(this), init] }
    }
}

/// Todo lo que el motor necesita para dibujar la webcam sobre el video.
#[derive(Clone)]
pub struct WebcamFeed {
    pub camera: Arc<SharedCamera>,
    /// Se puede cambiar en plena grabación (atajo para ocultar/mostrar el PiP).
    pub visible: Arc<AtomicBool>,
    pub shape: PipShape,
    pub corner: PipCorner,
    /// Lado del PiP como fracción del lado corto del video.
    pub fraction: f64,
}

impl WebcamFeed {
    /// Dibuja el PiP sobre un frame de pantalla, **en el mismo buffer**.
    /// Devuelve si dibujó. Si no hay cámara, frame todavía, o está oculto, no toca nada.
    pub fn composite(&self, sample: &CMSampleBuffer) -> bool {
        if !self.visible.load(Ordering::Relaxed) {
            return false;
        }
        with_bgra(sample, Access::ReadWrite, |bytes, layout| {
            self.camera.with_latest(|cam| {
                let rect =
                    pip_rect_fraction(layout.width, layout.height, self.corner, self.fraction);
                let mut screen = FrameMut {
                    data: bytes,
                    width: layout.width,
                    height: layout.height,
                    stride: layout.stride,
                };
                blit_pip(&mut screen, &cam.as_ref(), rect, self.shape)
            })
        })
        .flatten()
        .unwrap_or(false)
    }
}

/// Sesión de cámara en marcha. Al soltarla se apaga la cámara (y el punto verde).
pub struct Camera {
    session: Retained<AVCaptureSession>,
    // SCK/AVFoundation guardan el delegate SIN retenerlo: tiene que vivir acá.
    _delegate: Retained<CameraOutput>,
    _output: Retained<AVCaptureVideoDataOutput>,
    _queue: DispatchRetained<DispatchQueue>,
    shared: Arc<SharedCamera>,
}

impl Camera {
    /// Enciende la cámara `device_id` (o la predeterminada). Pide el permiso si
    /// hace falta y espera la respuesta del usuario.
    pub fn start(device_id: Option<&str>) -> Result<Self, Error> {
        match permissions::camera_status() {
            MediaAccess::Authorized => {}
            MediaAccess::NotDetermined => {
                if !permissions::request_camera() {
                    return Err(Error::Permission("cámara"));
                }
            }
            MediaAccess::Denied | MediaAccess::Restricted => {
                return Err(Error::Permission("cámara"));
            }
        }

        // SAFETY: todo el bloque usa API de AVFoundation con objetos que viven
        // hasta el final de la función o dentro de `Camera`.
        unsafe {
            let media = AVMediaTypeVideo.ok_or(Error::Av("sin tipo de medio de video".into()))?;
            let device = match device_id {
                Some(id) => AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(id)),
                None => AVCaptureDevice::defaultDeviceWithMediaType(media),
            }
            .ok_or_else(|| Error::Av("no encontré la cámara elegida".into()))?;

            let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device)
                .map_err(|e| Error::Av(describe(&e)))?;

            let session = AVCaptureSession::new();
            if !session.canAddInput(&input) {
                return Err(Error::Av("la sesión no acepta esa cámara".into()));
            }
            session.addInput(&input);

            let output = AVCaptureVideoDataOutput::new();
            // BGRA: el mismo formato que ScreenCaptureKit, así componemos sin convertir.
            let key: &NSString =
                &*(kCVPixelBufferPixelFormatTypeKey as *const _ as *const NSString);
            let format = NSNumber::new_u32(kCVPixelFormatType_32BGRA);
            let settings: Retained<NSDictionary<NSString, AnyObject>> =
                NSDictionary::from_slices(&[key], &[&*format as &AnyObject]);
            output.setVideoSettings(Some(&settings));
            // Si vamos lentos preferimos perder un frame a acumular latencia.
            output.setAlwaysDiscardsLateVideoFrames(true);

            let shared = Arc::new(SharedCamera::default());
            let delegate = CameraOutput::new(Arc::clone(&shared));
            let queue = DispatchQueue::new("dev.grabalo.camera", None);
            output.setSampleBufferDelegate_queue(
                Some(ProtocolObject::from_ref(&*delegate)),
                Some(&queue),
            );

            if !session.canAddOutput(&output) {
                return Err(Error::Av("la sesión no acepta la salida de video".into()));
            }
            session.addOutput(&output);
            session.startRunning();

            Ok(Self {
                session,
                _delegate: delegate,
                _output: output,
                _queue: queue,
                shared,
            })
        }
    }

    pub fn shared(&self) -> Arc<SharedCamera> {
        Arc::clone(&self.shared)
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: la sesión es nuestra y sigue viva.
        unsafe { self.session.stopRunning() };
        self.shared.clear();
    }
}
