//! Escritura del archivo de salida con `AVAssetWriter`.
//!
//! Recibe los sample buffers crudos de ScreenCaptureKit y:
//!   1. descarta los que caen en un tramo pausado ([`PauseClock`]),
//!   2. les corrige el timestamp para que el video quede continuo,
//!   3. los entrega al input correspondiente (video / audio sistema / mic).
//!
//! Línea de tiempo: la sesión del writer arranca en 0. `origin` es el instante
//! (reloj del host) en que empezó la captura; todo PTS se mide relativo a él.

use std::path::PathBuf;
use std::ptr::{null_mut, NonNull};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::Duration;

use block2::RcBlock;
use grabalo_core::ports::{Container, VideoCodec};
use grabalo_core::session::PauseClock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_av_foundation::{
    AVAssetWriter, AVAssetWriterInput, AVAssetWriterStatus, AVFileTypeMPEG4,
    AVFileTypeQuickTimeMovie, AVMediaTypeAudio, AVMediaTypeVideo, AVVideoAverageBitRateKey,
    AVVideoCodecKey, AVVideoCodecTypeH264, AVVideoCodecTypeHEVC, AVVideoCompressionPropertiesKey,
    AVVideoExpectedSourceFrameRateKey, AVVideoHeightKey, AVVideoMaxKeyFrameIntervalKey,
    AVVideoWidthKey,
};
use objc2_avf_audio::{AVEncoderBitRateKey, AVFormatIDKey, AVNumberOfChannelsKey, AVSampleRateKey};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMClock, CMSampleBuffer, CMSampleTimingInfo, CMTime, CMTimeFlags};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

use crate::capture::SampleKind;
use crate::error::{describe, Error};

const NS_PER_SEC: i128 = 1_000_000_000;

#[derive(Debug, Clone)]
pub struct WriterConfig {
    pub path: PathBuf,
    pub container: Container,
    pub codec: VideoCodec,
    pub width: usize,
    pub height: usize,
    pub fps: u32,
    pub system_audio: bool,
    pub microphone: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    pub video_frames: u64,
    pub audio_buffers: u64,
    pub mic_buffers: u64,
    /// Buffers que el writer no pudo aceptar a tiempo (input saturado).
    pub dropped: u64,
    /// De los descartados, cuántos eran de audio. Un frame de video perdido pasa
    /// desapercibido; un fragmento de audio perdido se escucha como un corte.
    pub audio_dropped: u64,
    /// Duración efectiva del video, descontadas las pausas.
    pub duration: Duration,
}

impl State {
    fn record_drop(&mut self, kind: SampleKind) {
        self.stats.dropped += 1;
        if kind != SampleKind::Video {
            self.stats.audio_dropped += 1;
        }
    }
}

struct State {
    writer: Retained<AVAssetWriter>,
    video: Retained<AVAssetWriterInput>,
    system_audio: Option<Retained<AVAssetWriterInput>>,
    microphone: Option<Retained<AVAssetWriterInput>>,
    clock: PauseClock,
    origin_ns: i128,
    last_end_ns: i128,
    stats: Stats,
    finished: bool,
}

// SAFETY: AVAssetWriter y sus inputs son seguros de usar desde cualquier hilo
// siempre que no haya llamadas concurrentes. Todo acceso pasa por el Mutex.
unsafe impl Send for State {}

pub struct MediaWriter {
    state: Mutex<State>,
}

impl MediaWriter {
    /// `origin`: reloj del host al momento de arrancar la captura.
    pub fn create(cfg: &WriterConfig, origin: CMTime) -> Result<Self, Error> {
        if cfg.path.exists() {
            // AVAssetWriter falla si el archivo existe; mejor un error claro.
            return Err(Error::Av(format!("ya existe {}", cfg.path.display())));
        }
        let path = cfg
            .path
            .to_str()
            .ok_or(Error::Config("la ruta de salida no es UTF-8"))?;

        // SAFETY: construcción de objetos ObjC con argumentos válidos.
        unsafe {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let file_type = match cfg.container {
                Container::Mp4 => AVFileTypeMPEG4,
                Container::Mov => AVFileTypeQuickTimeMovie,
            }
            .ok_or_else(|| Error::Av("tipo de archivo no disponible".into()))?;

            let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&url, file_type)
                .map_err(|e| Error::Av(describe(&e)))?;

            let video = make_input(AVMediaTypeVideo, &video_settings(cfg))?;
            let system_audio = cfg
                .system_audio
                .then(|| make_input(AVMediaTypeAudio, &audio_settings(2)))
                .transpose()?;
            let microphone = cfg
                .microphone
                .then(|| make_input(AVMediaTypeAudio, &audio_settings(1)))
                .transpose()?;

            for input in [Some(&video), system_audio.as_ref(), microphone.as_ref()]
                .into_iter()
                .flatten()
            {
                if !writer.canAddInput(input) {
                    return Err(Error::Av("el writer rechazó un input".into()));
                }
                writer.addInput(input);
            }

            if !writer.startWriting() {
                return Err(Error::Av(writer_error(&writer)));
            }
            writer.startSessionAtSourceTime(CMTime::new(0, 1));

            Ok(Self {
                state: Mutex::new(State {
                    writer,
                    video,
                    system_audio,
                    microphone,
                    clock: PauseClock::new(),
                    origin_ns: cm_ns(origin),
                    last_end_ns: 0,
                    stats: Stats::default(),
                    finished: false,
                }),
            })
        }
    }

    /// Instante actual (reloj del host) en ns relativos al origen.
    fn now_rel(st: &State) -> Duration {
        let rel = host_ns() - st.origin_ns;
        Duration::from_nanos(rel.max(0) as u64)
    }

    pub fn pause(&self) {
        let mut st = self.state.lock().unwrap();
        let now = Self::now_rel(&st);
        st.clock.pause(now);
    }

    pub fn resume(&self) {
        let mut st = self.state.lock().unwrap();
        let now = Self::now_rel(&st);
        st.clock.resume(now);
    }

    pub fn is_paused(&self) -> bool {
        self.state.lock().unwrap().clock.is_paused()
    }

    /// Duración grabada hasta ahora (sin pausas).
    pub fn elapsed(&self) -> Duration {
        let mut st = self.state.lock().unwrap();
        Duration::from_nanos(current_end_ns(&mut st).max(0) as u64)
    }

    /// Punto de entrada desde el callback de SCK (cola serial).
    pub fn handle(&self, kind: SampleKind, buf: &CMSampleBuffer) {
        let mut st = self.state.lock().unwrap();
        if st.finished {
            return;
        }

        // SAFETY: getters de CoreMedia sobre un buffer válido durante el callback.
        let (ready, has_image, pts) = unsafe {
            (
                buf.data_is_ready(),
                buf.image_buffer().is_some(),
                cm_ns(buf.presentation_time_stamp()),
            )
        };
        if !ready || (kind == SampleKind::Video && !has_image) {
            return; // frames "idle" de SCK: sin contenido
        }

        let rel = pts - st.origin_ns;
        if rel < 0 {
            return; // anterior al inicio de la grabación
        }
        let Some(adjusted) = st.clock.adjust(Duration::from_nanos(rel as u64)) else {
            return; // cae en un tramo pausado
        };
        let new_pts = adjusted.as_nanos() as i128;

        let input = match kind {
            SampleKind::Video => Some(&st.video),
            SampleKind::SystemAudio => st.system_audio.as_ref(),
            SampleKind::Microphone => st.microphone.as_ref(),
        };
        let Some(input) = input else { return };

        // SAFETY: input válido mientras `st` esté bloqueado.
        if !unsafe { input.isReadyForMoreMediaData() } {
            st.record_drop(kind);
            return;
        }

        let retimed = match retime(buf, new_pts - pts) {
            Ok(b) => b,
            Err(msg) => {
                tracing::warn!("retiming falló: {msg}");
                st.record_drop(kind);
                return;
            }
        };

        // SAFETY: buffer válido; el input copia/retiene lo que necesite.
        if !unsafe { input.appendSampleBuffer(&retimed) } {
            tracing::warn!("appendSampleBuffer falló: {}", writer_error(&st.writer));
            st.record_drop(kind);
            return;
        }

        match kind {
            SampleKind::Video => {
                st.stats.video_frames += 1;
                st.last_end_ns = st.last_end_ns.max(new_pts);
            }
            SampleKind::SystemAudio => {
                st.stats.audio_buffers += 1;
                st.last_end_ns = st.last_end_ns.max(new_pts);
            }
            SampleKind::Microphone => {
                st.stats.mic_buffers += 1;
                st.last_end_ns = st.last_end_ns.max(new_pts);
            }
        }
    }

    /// Aborta sin producir archivo válido (arranque fallido, cancelación).
    pub fn cancel(&self) {
        let mut st = self.state.lock().unwrap();
        if st.finished {
            return;
        }
        st.finished = true;
        // SAFETY: cancelar es válido en cualquier estado de escritura.
        unsafe { st.writer.cancelWriting() };
    }

    /// Cierra el archivo. Idempotente: la segunda llamada devuelve error.
    pub fn finish(&self) -> Result<Stats, Error> {
        let (writer, mut stats) = {
            let mut st = self.state.lock().unwrap();
            if st.finished {
                return Err(Error::Av("el writer ya estaba cerrado".into()));
            }
            st.finished = true;
            // El final es el tiempo real grabado, no el último frame de video:
            // con la pantalla quieta ScreenCaptureKit no emite frames y, si no,
            // se descartaría todo el audio posterior.
            let end_ns = current_end_ns(&mut st);
            // SAFETY: cerramos inputs una sola vez.
            unsafe {
                st.video.markAsFinished();
                if let Some(i) = &st.system_audio {
                    i.markAsFinished();
                }
                if let Some(i) = &st.microphone {
                    i.markAsFinished();
                }
                st.writer
                    .endSessionAtSourceTime(CMTime::new(end_ns.max(0) as i64, 1_000_000_000));
            }
            st.stats.duration = Duration::from_nanos(end_ns.max(0) as u64);
            (st.writer.clone(), st.stats)
        };

        let (tx, rx) = mpsc::channel::<()>();
        let done = RcBlock::new(move || {
            let _ = tx.send(());
        });
        // SAFETY: el bloque no captura nada no-Send salvo el Sender.
        unsafe { writer.finishWritingWithCompletionHandler(&done) };
        rx.recv_timeout(Duration::from_secs(30))
            .map_err(|_| Error::Timeout("finishWriting"))?;

        // SAFETY: getter.
        if unsafe { writer.status() } != AVAssetWriterStatus::Completed {
            return Err(Error::Av(writer_error(&writer)));
        }
        stats.duration = stats.duration.max(Duration::ZERO);
        Ok(stats)
    }
}

fn writer_error(writer: &AVAssetWriter) -> String {
    // SAFETY: getter.
    unsafe { writer.error() }
        .map(|e| describe(&e))
        .unwrap_or_else(|| "error desconocido".into())
}

unsafe fn make_input(
    media_type: Option<&'static NSString>,
    settings: &NSDictionary<NSString, AnyObject>,
) -> Result<Retained<AVAssetWriterInput>, Error> {
    let media_type = media_type.ok_or_else(|| Error::Av("media type no disponible".into()))?;
    let input = unsafe {
        AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(media_type, Some(settings))
    };
    unsafe { input.setExpectsMediaDataInRealTime(true) };
    Ok(input)
}

fn dict(pairs: &[(&NSString, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys: Vec<&NSString> = pairs.iter().map(|p| p.0).collect();
    let vals: Vec<&AnyObject> = pairs.iter().map(|p| p.1).collect();
    NSDictionary::from_slices(&keys, &vals)
}

fn video_settings(cfg: &WriterConfig) -> Retained<NSDictionary<NSString, AnyObject>> {
    let bitrate = target_bitrate(cfg.width, cfg.height, cfg.fps, cfg.codec);

    // SAFETY: las claves son constantes estáticas del sistema (siempre Some en macOS ≥ 10.7+).
    unsafe {
        let codec: &NSString = match cfg.codec {
            VideoCodec::H264 => AVVideoCodecTypeH264,
            VideoCodec::Hevc => AVVideoCodecTypeHEVC,
        }
        .expect("AVVideoCodecType");

        let compression = dict(&[
            (
                AVVideoAverageBitRateKey.expect("key"),
                &NSNumber::new_u64(bitrate),
            ),
            (
                AVVideoExpectedSourceFrameRateKey.expect("key"),
                &NSNumber::new_u32(cfg.fps),
            ),
            (
                AVVideoMaxKeyFrameIntervalKey.expect("key"),
                &NSNumber::new_u32(cfg.fps * 2),
            ),
        ]);

        dict(&[
            (AVVideoCodecKey.expect("key"), codec),
            (
                AVVideoWidthKey.expect("key"),
                &NSNumber::new_usize(cfg.width),
            ),
            (
                AVVideoHeightKey.expect("key"),
                &NSNumber::new_usize(cfg.height),
            ),
            (AVVideoCompressionPropertiesKey.expect("key"), &compression),
        ])
    }
}

fn audio_settings(channels: u32) -> Retained<NSDictionary<NSString, AnyObject>> {
    // 'aac ' = kAudioFormatMPEG4AAC
    let aac = u32::from_be_bytes(*b"aac ");
    // SAFETY: constantes estáticas del sistema.
    unsafe {
        dict(&[
            (AVFormatIDKey.expect("key"), &NSNumber::new_u32(aac)),
            (AVSampleRateKey.expect("key"), &NSNumber::new_u32(48_000)),
            (
                AVNumberOfChannelsKey.expect("key"),
                &NSNumber::new_u32(channels),
            ),
            (
                AVEncoderBitRateKey.expect("key"),
                &NSNumber::new_u32(64_000 * channels),
            ),
        ])
    }
}

/// Bitrate objetivo por bits-por-pixel: texto nítido sin disparar el tamaño.
pub fn target_bitrate(width: usize, height: usize, fps: u32, codec: VideoCodec) -> u64 {
    let bpp = match codec {
        VideoCodec::H264 => 0.08,
        VideoCodec::Hevc => 0.055,
    };
    let raw = (width as f64 * height as f64 * f64::from(fps) * bpp) as u64;
    raw.clamp(2_000_000, 80_000_000)
}

fn host_ns() -> i128 {
    // SAFETY: el reloj del host siempre existe.
    let clock: CFRetained<CMClock> = unsafe { CMClock::host_time_clock() };
    cm_ns(unsafe { clock.time() })
}

/// Origen de la línea de tiempo: ahora, en el reloj del host.
pub fn host_now() -> CMTime {
    // SAFETY: igual que arriba.
    unsafe { CMClock::host_time_clock().time() }
}

/// Fin de la sesión: lo que haya llegado más tarde entre el último contenido
/// escrito y el tiempo real transcurrido (ya sin pausas). `wall` es `None` si
/// ahora mismo estamos en una pausa: ahí vale lo último escrito.
fn session_end_ns(last_media_ns: i128, wall_ns: Option<i128>) -> i128 {
    wall_ns.map_or(last_media_ns, |w| w.max(last_media_ns))
}

fn current_end_ns(st: &mut State) -> i128 {
    let rel = cm_ns(host_now()) - st.origin_ns;
    let wall = (rel > 0)
        .then(|| st.clock.adjust(Duration::from_nanos(rel as u64)))
        .flatten()
        .map(|d| d.as_nanos() as i128);
    session_end_ns(st.last_end_ns, wall)
}

fn cm_ns(t: CMTime) -> i128 {
    if !t.flags.contains(CMTimeFlags::Valid) || t.timescale == 0 {
        return 0;
    }
    i128::from(t.value) * NS_PER_SEC / i128::from(t.timescale)
}

fn ns_cm(ns: i128) -> CMTime {
    // SAFETY: constructor puro.
    unsafe { CMTime::new(ns as i64, 1_000_000_000) }
}

/// Copia el buffer corriendo `delta_ns` sus timestamps.
fn retime(buf: &CMSampleBuffer, delta_ns: i128) -> Result<CFRetained<CMSampleBuffer>, String> {
    // SAFETY: protocolo estándar de CoreMedia: primero pedimos cuántas
    // entradas hay, después las leemos, las corremos y creamos la copia.
    unsafe {
        let mut needed = 0;
        let status = buf.sample_timing_info_array(0, null_mut(), &mut needed);
        if status != 0 && needed == 0 {
            return Err(format!("timing info OSStatus {status}"));
        }
        let n = needed.max(1);
        let mut infos: Vec<CMSampleTimingInfo> = (0..n).map(|_| std::mem::zeroed()).collect();
        let mut got = 0;
        let status = buf.sample_timing_info_array(n, infos.as_mut_ptr(), &mut got);
        if status != 0 {
            return Err(format!("timing info OSStatus {status}"));
        }

        for info in &mut infos {
            if info
                .presentationTimeStamp
                .flags
                .contains(CMTimeFlags::Valid)
            {
                info.presentationTimeStamp = ns_cm(cm_ns(info.presentationTimeStamp) + delta_ns);
            }
            if info.decodeTimeStamp.flags.contains(CMTimeFlags::Valid) {
                info.decodeTimeStamp = ns_cm(cm_ns(info.decodeTimeStamp) + delta_ns);
            }
        }

        let mut out: *mut CMSampleBuffer = null_mut();
        let status = CMSampleBuffer::create_copy_with_new_timing(
            None,
            buf,
            n,
            infos.as_ptr(),
            NonNull::from(&mut out),
        );
        if status != 0 {
            return Err(format!("CreateCopyWithNewTiming OSStatus {status}"));
        }
        NonNull::new(out)
            .map(|p| CFRetained::from_raw(p))
            .ok_or_else(|| "buffer nulo".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::session_end_ns;

    #[test]
    fn a_still_screen_does_not_truncate_the_session() {
        // 15 s grabados pero el último frame de video fue a los 1,3 s:
        // el archivo tiene que durar 15 s, no 1,3.
        let last_frame = 1_300_000_000;
        let wall = 15_000_000_000;
        assert_eq!(session_end_ns(last_frame, Some(wall)), wall);
    }

    #[test]
    fn the_end_never_goes_before_content_already_written() {
        // Si el reloj redondea para abajo, no se corta lo ya escrito.
        assert_eq!(session_end_ns(5_000, Some(4_000)), 5_000);
    }

    #[test]
    fn during_a_pause_only_written_content_counts() {
        assert_eq!(session_end_ns(7_000, None), 7_000);
    }

    use super::*;

    #[test]
    fn bitrate_scales_with_resolution_and_is_clamped() {
        let fhd = target_bitrate(1920, 1080, 30, VideoCodec::H264);
        let uhd = target_bitrate(3840, 2160, 30, VideoCodec::H264);
        assert!(uhd > fhd);
        assert_eq!(target_bitrate(100, 100, 5, VideoCodec::H264), 2_000_000);
        assert_eq!(
            target_bitrate(7680, 4320, 120, VideoCodec::H264),
            80_000_000
        );
    }

    #[test]
    fn hevc_needs_fewer_bits_than_h264() {
        let h264 = target_bitrate(1920, 1080, 60, VideoCodec::H264);
        let hevc = target_bitrate(1920, 1080, 60, VideoCodec::Hevc);
        assert!(hevc < h264);
    }

    #[test]
    fn cm_time_roundtrip_through_nanoseconds() {
        let ns = 1_234_567_890_i128;
        assert_eq!(cm_ns(ns_cm(ns)), ns);
    }

    #[test]
    fn invalid_cm_time_reads_as_zero() {
        // SAFETY: CMTime es POD; todo en cero = inválido.
        let t: CMTime = unsafe { std::mem::zeroed() };
        assert_eq!(cm_ns(t), 0);
    }
}
