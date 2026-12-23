use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2, Align, Layout, RichText};
use grabalo_core::i18n::{tr, trf, Key, Lang, LanguagePref};
use grabalo_core::pip::WebcamSettings;
use grabalo_core::ports::{
    CaptureTarget, Container, RecordingConfig, Rect as AreaRect, VideoCodec,
};
use grabalo_core::settings::{
    resolve_microphone, toggle_audio, AudioSources, HotkeyError, HotkeySettings, Settings,
    DELAY_CHOICES, FPS_CHOICES,
};
use grabalo_macos::content::{DisplayInfo, WindowInfo};
use grabalo_macos::microphones::MicInfo;
use grabalo_macos::writer::Stats;

use crate::minibar::{self, BarAction};
use crate::permission_ui::{self, Snapshot};

use crate::hotkeys::{self, ApplyError, HotkeyAction, Hotkeys};
use crate::overlay::{Outcome, Selector};
use crate::recorder::{Cmd, Event, Failure, Recorder, WebcamConfig};
use crate::store;
use crate::theme;
use crate::tray::{Tray, TrayAction};
use crate::webcam_ui::{self, WebcamUi};
use crate::widgets::{self, Icon};

pub const WINDOW_WIDTH: f32 = 320.0;
/// Márgenes verticales del panel (arriba + abajo): se suman al contenido medido.
const PANEL_V_MARGIN: f32 = 28.0;
/// Cuántas veces insistimos con un mismo alto si el sistema no lo respeta.
const MAX_FIT_ATTEMPTS: u8 = 3;

/// Alto del contenido ya colocado: del `top` inicial hasta donde caería el
/// próximo widget, sin el espaciado que se agrega después del último.
fn content_height(ui: &egui::Ui, top: f32) -> f32 {
    (ui.cursor().top() - top - ui.spacing().item_spacing.y).max(0.0)
}

/// ¿Hay que pedirle al sistema un nuevo alto de ventana?
///
/// Se compara contra el alto REAL de la ventana cuando se conoce, no contra lo
/// último que pedimos: si el sistema ignoró o cambió el tamaño, lo pedido y lo
/// real divergen y un cache de "ya lo apliqué" dejaría la ventana mal para
/// siempre. `attempts` evita insistir sin fin si el sistema lo limita.
fn should_resize(actual: Option<f32>, target: f32, attempts: u8) -> bool {
    let off = actual.is_none_or(|a| (a - target).abs() > 1.5);
    off && attempts < MAX_FIT_ATTEMPTS
}
/// Aun sin retraso esperamos un instante: da tiempo a que el selector o el
/// panel dejen de estar en pantalla antes del primer frame capturado.
const SETTLE: Duration = Duration::from_millis(350);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Idle,
    /// Cuenta regresiva (o breve espera) antes de empezar.
    Countdown,
    /// Pedimos arrancar y esperamos la confirmación del hilo.
    Starting,
    Recording,
    Paused,
    /// Pedimos detener y esperamos que se cierre el archivo.
    Stopping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Screen,
    Window,
    Area,
}

/// Lo que se va a grabar, fijado al apretar "Grabar" (no cambia durante la cuenta).
#[derive(Debug, Clone, Copy)]
struct Pending {
    target: CaptureTarget,
    use_main_display: bool,
}

pub struct GrabaloApp {
    recorder: Recorder,
    tray: Option<Tray>,
    hotkeys: Option<Hotkeys>,
    webcam: WebcamUi,
    microphones: Vec<MicInfo>,
    /// Fuentes de audio que había antes de silenciar: no se guarda en disco,
    /// solo sirve para que "Audio" vuelva a donde estaba en esta sesión.
    audio_memory: Option<AudioSources>,
    mics_polled: Instant,
    status: Status,
    page: Page,
    settings: Settings,
    /// Idiomas del sistema, leídos al arrancar (no cambian con la app abierta).
    system_languages: Vec<String>,
    settings_note: String,
    mode: Mode,
    displays: Vec<DisplayInfo>,
    windows: Vec<WindowInfo>,
    window_id: Option<u32>,
    area: Option<AreaRect>,
    selector: Option<Selector>,
    pending: Option<Pending>,
    countdown_deadline: Option<Instant>,
    message: String,
    last_file: Option<PathBuf>,
    /// Alto que pide el contenido (medido en el último frame).
    measured_height: f32,
    fit_attempts: u8,
    perms: Snapshot,
    camera_requested: bool,
    window_hidden: bool,
    bar_live: Option<(i32, i32)>,
    bar_origin: Option<egui::Pos2>,
    last_heartbeat: Instant,
    /// Posición actual de la vista previa flotante (mientras está abierta).
    float_live: Option<(i32, i32)>,
    /// Origen fijado al abrir la ventana flotante; no cambia durante la sesión.
    float_origin: Option<egui::Pos2>,
    perms_polled: Instant,
    /// Alto según `min_rect`, solo para compararlo en el log con el del cursor.
    dbg_min_rect: f32,
    /// Último alto objetivo que se registró en el log (solo diagnóstico).
    last_logged_fit: f32,
    applied_height: f32,
}

impl GrabaloApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);

        let (settings, load_warning) = store::load();
        let system_languages = grabalo_macos::locale::preferred_languages();
        let lang0 = settings.language.resolve(&system_languages);

        let ctx = cc.egui_ctx.clone();
        let recorder = Recorder::spawn({
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        });
        recorder.send(Cmd::ListDisplays);
        recorder.send(Cmd::ListCameras);
        recorder.send(Cmd::ListMicrophones);

        // Si el tray o los atajos fallan, la app sigue siendo usable desde la ventana.
        let mut problems: Vec<String> = Vec::new();
        let tray = match Tray::new(lang0, {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        }) {
            Ok(t) => Some(t),
            Err(e) => {
                problems.push(trf(lang0, Key::NoTrayIcon, &[&e.to_string()]));
                None
            }
        };
        let hotkeys = match Hotkeys::new(&settings.hotkeys, move || ctx.request_repaint()) {
            Ok(h) => Some(h),
            Err(e) => {
                problems.push(trf(lang0, Key::NoGlobalHotkeys, &[&e.to_string()]));
                None
            }
        };
        problems.extend(load_warning.map(|w| match w {
            store::LoadWarning::Unreadable { err, backup } => {
                trf(lang0, Key::SettingsUnreadable, &[&err, &backup])
            }
            store::LoadWarning::CannotOpen(err) => trf(lang0, Key::SettingsCannotOpen, &[&err]),
        }));
        let message = problems.join(" · ");

        Self {
            recorder,
            tray,
            hotkeys,
            webcam: WebcamUi::default(),
            microphones: Vec::new(),
            audio_memory: None,
            mics_polled: Instant::now(),
            status: Status::Idle,
            page: Page::Main,
            settings,
            settings_note: String::new(),
            mode: Mode::Screen,
            displays: Vec::new(),
            windows: Vec::new(),
            window_id: None,
            area: None,
            selector: None,
            pending: None,
            countdown_deadline: None,
            message,
            last_file: None,
            measured_height: 236.0,
            fit_attempts: 0,
            perms: Snapshot::read(),
            system_languages,
            camera_requested: false,
            window_hidden: false,
            bar_live: None,
            bar_origin: None,
            last_heartbeat: Instant::now(),
            float_live: None,
            float_origin: None,
            perms_polled: Instant::now(),
            dbg_min_rect: 0.0,
            last_logged_fit: 0.0,
            applied_height: 236.0,
        }
    }

    // ---------------------------------------------------------------- ajustes

    fn out_dir(&self) -> PathBuf {
        self.settings
            .output_dir
            .clone()
            .unwrap_or_else(default_output_dir)
    }

    /// Guarda las preferencias. Un fallo no interrumpe nada: se avisa en la página.
    fn persist(&mut self) {
        if let Err(e) = store::save(&self.settings) {
            self.settings_note = trf(self.lang(), Key::SaveSettingsFailed, &[&e.to_string()]);
        }
    }

    /// Aplica atajos nuevos. Si la combinación está ocupada, se conserva la anterior.
    fn apply_hotkeys(&mut self, new: HotkeySettings) {
        let Some(hk) = &mut self.hotkeys else {
            self.settings.hotkeys = new;
            self.persist();
            return;
        };
        match hk.apply(&new) {
            Ok(()) => {
                self.settings.hotkeys = new;
                self.settings_note.clear();
                self.persist();
            }
            Err(e) => {
                let lang = self.lang();
                let why = match &e {
                    ApplyError::Invalid(invalid) => tr(lang, hotkey_error_key(*invalid)).to_owned(),
                    ApplyError::Register(reason) => reason.clone(),
                };
                self.settings_note = trf(lang, Key::HotkeyRejected, &[&why]);
            }
        }
    }

    /// Enciende o apaga la cámara según haga falta. La cámara solo vive mientras
    /// se graba (desde que se aprieta Grabar hasta que termina): fuera de eso no
    /// hay motivo para tenerla prendida, y el punto verde del sistema asusta.
    fn reconcile_camera(&mut self) {
        let needed = camera_needed(self.settings.webcam.enabled, self.status);
        if needed == self.camera_requested {
            return;
        }
        self.camera_requested = needed;
        let config = needed.then(|| webcam_config(&self.settings.webcam));
        tracing::info!(needed, "cámara");
        self.recorder.send(Cmd::SetWebcam(config));
    }

    // ---------------------------------------------------------------- acciones

    fn begin_selection(&mut self) {
        let lang = self.lang();
        match self.displays.first().cloned() {
            Some(d) => self.selector = Some(Selector::new(d, lang)),
            None => {
                self.message = tr(self.lang(), Key::NoDisplaysYet).into();
                self.recorder.send(Cmd::ListDisplays);
            }
        }
    }

    /// Resuelve el objetivo según el modo. `None` si falta algo por elegir
    /// (y en ese caso ya avisó o abrió el selector).
    fn resolve_target(&mut self) -> Option<Pending> {
        match self.mode {
            Mode::Screen => Some(Pending {
                target: CaptureTarget::Display { id: 0 },
                use_main_display: true,
            }),
            Mode::Window => match self.window_id {
                Some(id) => Some(Pending {
                    target: CaptureTarget::Window { id },
                    use_main_display: false,
                }),
                None => {
                    self.message = tr(self.lang(), Key::PickWindowFirst).into();
                    None
                }
            },
            Mode::Area => match (self.area, self.displays.first().map(|d| d.id)) {
                (Some(rect), Some(display_id)) => Some(Pending {
                    target: CaptureTarget::Area { display_id, rect },
                    use_main_display: false,
                }),
                _ => {
                    self.begin_selection();
                    None
                }
            },
        }
    }

    /// Botón "Grabar": fija el objetivo y arranca la cuenta regresiva.
    fn begin_start(&mut self) {
        if self.status != Status::Idle {
            return;
        }
        // Sin permiso de pantalla ScreenCaptureKit falla con un error críptico (o
        // graba nada). Se comprueba acá porque es el punto común del botón, el
        // atajo y el selector de área.
        self.perms = Snapshot::read();
        self.perms_polled = Instant::now();
        if !self.perms.screen {
            // La primera vez esto muestra el diálogo del sistema; si ya se negó
            // no hace nada visible y el aviso del panel explica el resto.
            grabalo_macos::permissions::request_screen_recording();
            self.message = permission_ui::Problem::Screen.message(self.lang()).into();
            return;
        }
        let Some(pending) = self.resolve_target() else {
            return;
        };
        self.pending = Some(pending);
        self.message.clear();
        self.status = Status::Countdown;
        self.countdown_deadline = Some(Instant::now() + self.countdown_duration());
    }

    fn countdown_duration(&self) -> Duration {
        if self.settings.delay_secs == 0 {
            SETTLE
        } else {
            Duration::from_secs(u64::from(self.settings.delay_secs))
        }
    }

    fn cancel_countdown(&mut self) {
        if self.status == Status::Countdown {
            self.status = Status::Idle;
            self.pending = None;
            self.countdown_deadline = None;
        }
    }

    /// Terminó la cuenta: ahora sí se manda a grabar.
    fn start_now(&mut self) {
        self.countdown_deadline = None;
        let Some(pending) = self.pending.take() else {
            self.status = Status::Idle;
            return;
        };
        let ext = self.settings.container.extension();
        let output = self
            .out_dir()
            .join(format!("grabalo-{}.{ext}", timestamp()));
        let mut config = RecordingConfig::new(pending.target, output);
        config.fps = self.settings.fps;
        config.codec = self.settings.codec;
        config.container = self.settings.container;
        config.show_cursor = self.settings.show_cursor;
        config.capture_system_audio = self.settings.system_audio;
        config.capture_microphone = self.settings.microphone;
        // Si el micrófono elegido ya no está conectado se usa el predeterminado:
        // la grabación no debe fallar por unos auriculares desenchufados.
        config.microphone_device = resolve_microphone(
            self.settings.microphone_device.as_deref(),
            self.microphones.iter().map(|m| m.id.as_str()),
        );

        self.status = Status::Starting;
        self.recorder.send(Cmd::Start {
            config,
            use_main_display: pending.use_main_display,
        });
    }

    fn toggle_pause(&mut self) {
        match self.status {
            Status::Recording => self.recorder.send(Cmd::Pause),
            Status::Paused => self.recorder.send(Cmd::Resume),
            _ => {}
        }
    }

    fn stop(&mut self) {
        tracing::info!(status = ?self.status, "stop() pedido desde la interfaz");
        match self.status {
            Status::Countdown => self.cancel_countdown(),
            Status::Recording | Status::Paused => {
                self.status = Status::Stopping;
                self.recorder.send(Cmd::Stop);
            }
            _ => {}
        }
    }

    /// Muestra la última grabación seleccionada en Finder. Si ya no existe (la
    /// movieron o la borraron) lo dice, en vez de abrir una carpeta cualquiera.
    fn reveal_last_file(&mut self) {
        let Some(path) = self.last_file.clone() else {
            return;
        };
        if path.exists() {
            let _ = Command::new("open").arg("-R").arg(&path).spawn();
        } else {
            self.message = trf(self.lang(), Key::FileGone, &[&file_label(&path)]);
        }
    }

    /// Prepara la subida a YouTube sin API: abre la página de subida de YouTube
    /// Studio en el navegador y deja el archivo señalado en Finder para arrastrarlo.
    /// Con la API oficial, los videos de un proyecto sin auditar quedan privados.
    fn upload_to_youtube(&mut self) {
        let Some(path) = self.last_file.clone() else {
            return;
        };
        if !path.exists() {
            self.message = trf(self.lang(), Key::FileGone, &[&file_label(&path)]);
            return;
        }
        let _ = Command::new("open").arg(YOUTUBE_UPLOAD_URL).spawn();
        let _ = Command::new("open").arg("-R").arg(&path).spawn();
        self.message = trf(self.lang(), Key::DragToYoutube, &[&file_label(&path)]);
    }

    fn open_folder(&self) {
        let dir = self.out_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = Command::new("open").arg(&dir).spawn();
    }

    // ----------------------------------------------------------------- eventos

    fn drain_events(&mut self) {
        while let Ok(event) = self.recorder.events.try_recv() {
            match event {
                Event::Displays(list) => self.displays = list,
                Event::Windows(list) => {
                    // Si la ventana elegida se cerró, la soltamos.
                    if let Some(id) = self.window_id {
                        if !list.iter().any(|w| w.id == id) {
                            self.window_id = None;
                        }
                    }
                    self.windows = list;
                }
                Event::Cameras(list) => self.webcam.set_cameras(list),
                Event::Microphones(list) => self.microphones = list,
                Event::CameraReady { shared, visible } => self.webcam.on_ready(shared, visible),
                Event::CameraOff => self.webcam.on_off(),
                Event::CameraFailed(msg) => {
                    // Sin cámara no tiene sentido dejarla "activada": el próximo
                    // arranque volvería a fallar y a pedir el permiso.
                    self.webcam.on_off();
                    self.settings.webcam.enabled = false;
                    self.persist();
                    self.message = trf(self.lang(), Key::CameraFailed, &[&msg]);
                }
                Event::Started | Event::Resumed => self.status = Status::Recording,
                Event::Paused => self.status = Status::Paused,
                Event::Stopped { path, stats } => {
                    self.status = Status::Idle;
                    self.message = format!(
                        "{} · {}",
                        saved_message(
                            self.lang(),
                            stats,
                            self.settings.system_audio,
                            self.settings.microphone
                        ),
                        file_label(&path)
                    );
                    self.last_file = Some(path);
                }
                Event::Interrupted {
                    path,
                    stats,
                    reason,
                } => {
                    self.status = Status::Idle;
                    let lang = self.lang();
                    let saved = stats
                        .map(|s| {
                            trf(
                                lang,
                                Key::SavedSoFar,
                                &[&format!("{:.1}", s.duration.as_secs_f64())],
                            )
                        })
                        .unwrap_or_default();
                    self.message = trf(lang, Key::RecordingStopped, &[&reason, &saved]);
                    self.last_file = Some(path);
                }
                Event::Failed(msg) => {
                    // Un fallo al arrancar vuelve a Idle; uno en pausa/reanudar conserva el estado real.
                    if matches!(self.status, Status::Starting | Status::Stopping) {
                        self.status = Status::Idle;
                    }
                    self.message = match msg {
                        Failure::NoDisplay => tr(self.lang(), Key::NoDisplayFound).to_owned(),
                        Failure::CreateDir { dir, err } => {
                            trf(self.lang(), Key::CreateDirFailed, &[&dir, &err])
                        }
                        Failure::Other(text) => text,
                    };
                }
            }
        }
    }

    fn drain_tray(&mut self, ctx: &egui::Context) {
        let Some(tray) = &self.tray else { return };
        let pending: Vec<_> = tray.actions.try_iter().collect();
        for action in pending {
            match action {
                TrayAction::ShowWindow => {
                    // Con la app sin ícono en el Dock, esta es la forma de traer la
                    // ventana al frente cuando otras la tapan.
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayAction::Record => self.begin_start(),
                TrayAction::TogglePause => self.toggle_pause(),
                TrayAction::Stop => self.stop(),
                TrayAction::OpenFolder => self.open_folder(),
                TrayAction::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
    }

    fn drain_hotkeys(&mut self) {
        let Some(hotkeys) = &self.hotkeys else { return };
        let pending: Vec<_> = hotkeys.actions.try_iter().collect();
        for action in pending {
            match action {
                HotkeyAction::Record => match self.status {
                    Status::Idle => self.begin_start(),
                    // Detener también cancela una cuenta regresiva en curso.
                    Status::Countdown | Status::Recording | Status::Paused => self.stop(),
                    Status::Starting | Status::Stopping => {}
                },
                HotkeyAction::Pause => self.toggle_pause(),
                HotkeyAction::Pip => match self.webcam.toggle_visible() {
                    Some(true) => self.message = tr(self.lang(), Key::WebcamShownMsg).into(),
                    Some(false) => self.message = tr(self.lang(), Key::WebcamHiddenMsg).into(),
                    None if self.settings.webcam.enabled => {
                        self.message = tr(self.lang(), Key::WebcamTurnsOnMsg).into();
                    }
                    None => self.message = tr(self.lang(), Key::WebcamOffMsg).into(),
                },
            }
        }
    }

    fn drive_selector(&mut self, ctx: &egui::Context) {
        let Some(selector) = &mut self.selector else {
            return;
        };
        match selector.show(ctx) {
            Outcome::Pending => ctx.request_repaint(),
            Outcome::Confirmed(rect) => {
                self.area = Some(rect);
                self.mode = Mode::Area;
                self.selector = None;
                // El botón del selector dice "Grabar": arranca sin otro clic.
                self.begin_start();
            }
            Outcome::Cancelled => {
                self.selector = None;
                // Cancelar sin tener un área previa no deja el modo "Área" vacío.
                if self.area.is_none() {
                    self.mode = Mode::Screen;
                }
            }
        }
    }

    /// Reconsulta los micrófonos cada pocos segundos mientras el selector está a la
    /// vista: así aparecen los auriculares que enchufás con la app abierta.
    fn poll_microphones(&mut self, ctx: &egui::Context) {
        const EVERY: Duration = Duration::from_secs(4);
        if !(self.settings.microphone && self.page == Page::Main && self.status == Status::Idle) {
            return;
        }
        if self.mics_polled.elapsed() >= EVERY {
            self.mics_polled = Instant::now();
            self.recorder.send(Cmd::ListMicrophones);
        }
        ctx.request_repaint_after(EVERY);
    }

    /// Vista previa flotante de la cámara durante la grabación. Recuerda dónde la
    /// dejó el usuario cuando se cierra.
    fn float_preview(&mut self, ctx: &egui::Context) {
        let recording = matches!(self.status, Status::Recording | Status::Paused);
        let wanted = recording
            && self.settings.webcam.enabled
            && self.settings.webcam.float_preview
            && self.webcam.is_active();
        if wanted {
            let monitor = ctx.input(|i| i.viewport().monitor_size);
            let lang = self.lang();
            let saved = self.float_live.or(self.settings.webcam.float_pos);
            let origin = *self
                .float_origin
                .get_or_insert_with(|| webcam_ui::float_origin(saved, monitor));
            if let Some(pos) = self
                .webcam
                .show_float(ctx, self.settings.webcam.shape, origin, lang)
            {
                self.float_live = Some(pos);
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        } else {
            self.float_origin = None;
            if let Some(live) = self.float_live.take() {
                if self.settings.webcam.float_pos != Some(live) {
                    self.settings.webcam.float_pos = Some(live);
                    self.persist();
                }
            }
        }
    }

    /// Oculta la ventana mientras se graba (si el usuario lo eligió) y la trae de
    /// vuelta al terminar, sea por detención, corte o fallo.
    ///
    /// Solo se oculta si el ícono de la barra de menú existe: es la única forma
    /// de detener la grabación sin la ventana (además de los atajos).
    fn sync_window_visibility(&mut self, ctx: &egui::Context) {
        let want_hidden = self.settings.hide_window_while_recording
            && self.tray.is_some()
            && matches!(self.status, Status::Recording | Status::Paused);
        if want_hidden != self.window_hidden {
            self.window_hidden = want_hidden;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(!want_hidden));
            if !want_hidden {
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            tracing::info!(hidden = want_hidden, "ventana principal");
        }
        // Con la ventana oculta hay que seguir procesando clics del menú y atajos.
        // Este latido deja constancia en el log de que el ciclo de la interfaz sigue vivo.
        if self.window_hidden && self.last_heartbeat.elapsed() >= Duration::from_secs(5) {
            self.last_heartbeat = Instant::now();
            tracing::info!("latido: la interfaz sigue procesando con la ventana oculta");
        }
    }

    /// Mini barra con cronómetro, pausa y detener mientras la ventana está oculta.
    /// Garantiza un control visible aunque la barra de menú esconda el ícono.
    fn mini_bar(&mut self, ctx: &egui::Context) {
        if self.window_hidden {
            let monitor = ctx.input(|i| i.viewport().monitor_size);
            let saved = self.bar_live.or(self.settings.minibar_pos);
            let origin = *self
                .bar_origin
                .get_or_insert_with(|| minibar::bar_origin(saved, monitor));
            let h = &self.settings.hotkeys;
            let lang = self.lang();
            let hint = trf(
                lang,
                Key::TipStopPause,
                &[
                    &hotkeys::describe(h, h.record_key),
                    &hotkeys::describe(h, h.pause_key),
                ],
            );
            let time = format_duration(self.recorder.elapsed());
            let paused = self.status == Status::Paused;
            let (pos, action) = minibar::show(ctx, origin, &time, paused, &hint, lang);
            if pos.is_some() {
                self.bar_live = pos;
            }
            match action {
                Some(BarAction::TogglePause) => self.toggle_pause(),
                Some(BarAction::Stop) => self.stop(),
                None => {}
            }
            ctx.request_repaint_after(Duration::from_millis(250));
        } else {
            self.bar_origin = None;
            if let Some(live) = self.bar_live.take() {
                if self.settings.minibar_pos != Some(live) {
                    self.settings.minibar_pos = Some(live);
                    self.persist();
                }
            }
        }
    }

    /// Reconsulta los permisos cada pocos segundos: si el usuario los activa en
    /// Ajustes del Sistema, el aviso desaparece solo.
    fn poll_permissions(&mut self, ctx: &egui::Context) {
        const EVERY: Duration = Duration::from_secs(3);
        if self.status != Status::Idle {
            return;
        }
        if self.perms_polled.elapsed() >= EVERY {
            self.perms_polled = Instant::now();
            self.perms = Snapshot::read();
        }
        ctx.request_repaint_after(EVERY);
    }

    fn tick_countdown(&mut self, ctx: &egui::Context) {
        if self.status != Status::Countdown {
            return;
        }
        match self.countdown_deadline {
            Some(deadline) if Instant::now() >= deadline => self.start_now(),
            Some(_) => ctx.request_repaint_after(Duration::from_millis(50)),
            None => self.status = Status::Idle,
        }
    }

    fn fit_window(&mut self, ctx: &egui::Context) {
        let target = self.measured_height.max(120.0);
        if (target - self.applied_height).abs() > 1.5 {
            self.fit_attempts = 0; // contenido nuevo: empezamos de cero
        }
        let actual = ctx.input(|i| i.viewport().inner_rect.map(|r| r.height()));
        if (target - self.last_logged_fit).abs() > 1.5 {
            self.last_logged_fit = target;
            tracing::info!(
                target,
                actual = ?actual,
                applied = self.applied_height,
                attempts = self.fit_attempts,
                min_rect = self.dbg_min_rect,
                "alto de ventana: el contenido cambió"
            );
        }
        if should_resize(actual, target, self.fit_attempts) {
            self.fit_attempts += 1;
            self.applied_height = target;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(WINDOW_WIDTH, target)));
            ctx.request_repaint();
        }
    }

    // ---------------------------------------------------------------------- UI

    fn mode_chips(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        let gap = ui.spacing().item_spacing.x;
        let w = (ui.available_width() - gap * 2.0) / 3.0;
        ui.horizontal(|ui| {
            if widgets::chip(
                ui,
                Icon::Screen,
                tr(lang, Key::ModeScreen),
                self.mode == Mode::Screen,
                w,
            )
            .clicked()
            {
                self.mode = Mode::Screen;
            }
            if widgets::chip(
                ui,
                Icon::Window,
                tr(lang, Key::ModeWindow),
                self.mode == Mode::Window,
                w,
            )
            .clicked()
            {
                self.mode = Mode::Window;
                self.recorder.send(Cmd::ListWindows);
            }
            if widgets::chip(
                ui,
                Icon::Area,
                tr(lang, Key::ModeArea),
                self.mode == Mode::Area,
                w,
            )
            .clicked()
            {
                self.mode = Mode::Area;
                if self.area.is_none() {
                    self.begin_selection();
                }
            }
        });
    }

    fn area_row(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        ui.horizontal(|ui| {
            let text = match self.area {
                Some(r) => format!("{} × {} pt", r.width, r.height),
                None => tr(lang, Key::NoAreaSelected).into(),
            };
            ui.label(RichText::new(text).size(12.0).color(theme::MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.area.is_some() {
                    tr(lang, Key::Change)
                } else {
                    tr(lang, Key::Choose)
                };
                if link(ui, label, theme::ACCENT).clicked() {
                    self.begin_selection();
                }
            });
        });
    }

    /// Selector de micrófono. Solo se muestra con el micrófono activado.
    fn microphone_row(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        let saved = self.settings.microphone_device.clone();
        let connected = resolve_microphone(
            saved.as_deref(),
            self.microphones.iter().map(|m| m.id.as_str()),
        );
        let default_name = self
            .microphones
            .iter()
            .find(|m| m.is_default)
            .map(|m| m.name.clone());
        let default_label = match &default_name {
            Some(name) => trf(lang, Key::DefaultMicNamed, &[&truncate(name, 24)]),
            None => tr(lang, Key::DefaultMicSystem).to_owned(),
        };
        let current = match &connected {
            Some(id) => self
                .microphones
                .iter()
                .find(|m| &m.id == id)
                .map_or(default_label.clone(), |m| truncate(&m.name, 34)),
            None => default_label.clone(),
        };

        let mut chosen = connected.clone();
        egui::ComboBox::from_id_salt("mic-picker")
            .width(ui.available_width())
            .selected_text(RichText::new(current).size(12.5))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut chosen, None, default_label.as_str());
                for mic in &self.microphones {
                    ui.selectable_value(&mut chosen, Some(mic.id.clone()), truncate(&mic.name, 46));
                }
            });
        if chosen != connected {
            self.settings.microphone_device = chosen;
            self.persist();
        }
        if saved.is_some() && connected.is_none() && !self.microphones.is_empty() {
            ui.label(
                RichText::new(tr(lang, Key::MicNotConnected))
                    .size(10.5)
                    .color(theme::MUTED),
            );
        }
    }

    fn window_row(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        let current = self
            .window_id
            .and_then(|id| self.windows.iter().find(|w| w.id == id))
            .map(|w| truncate(&w.label(), 30))
            .unwrap_or_else(|| tr(lang, Key::PickAWindow).into());

        ui.horizontal(|ui| {
            let width = (ui.available_width() - 66.0).max(120.0);
            egui::ComboBox::from_id_salt("window-picker")
                .width(width)
                .selected_text(RichText::new(current).size(12.5))
                .show_ui(ui, |ui| {
                    if self.windows.is_empty() {
                        ui.label(RichText::new(tr(lang, Key::NoWindows)).color(theme::MUTED));
                    }
                    for w in &self.windows {
                        ui.selectable_value(
                            &mut self.window_id,
                            Some(w.id),
                            truncate(&w.label(), 46),
                        );
                    }
                });
            if link(ui, tr(lang, Key::Refresh), theme::MUTED).clicked() {
                self.recorder.send(Cmd::ListWindows);
            }
        });
    }

    fn delay_row(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(lang, Key::Delay))
                    .size(12.0)
                    .color(theme::MUTED),
            );
            let gap = ui.spacing().item_spacing.x;
            let w = (ui.available_width() - gap * (DELAY_CHOICES.len() as f32 - 1.0))
                / DELAY_CHOICES.len() as f32;
            for d in DELAY_CHOICES {
                let label = if d == 0 {
                    "No".to_owned()
                } else {
                    format!("{d} s")
                };
                if widgets::pill(ui, &label, self.settings.delay_secs == d, w).clicked() {
                    self.settings.delay_secs = d;
                    self.persist();
                }
            }
        });
    }

    /// Idioma efectivo de la interfaz según la preferencia y el sistema.
    fn lang(&self) -> Lang {
        self.settings.language.resolve(&self.system_languages)
    }

    fn language_row(&mut self, ui: &mut egui::Ui) -> bool {
        let lang = self.lang();
        let label = |pref: LanguagePref| -> String {
            match pref {
                LanguagePref::Auto => tr(lang, Key::LanguageAuto).to_owned(),
                LanguagePref::Es => Lang::Es.native_name().to_owned(),
                LanguagePref::En => Lang::En.native_name().to_owned(),
                LanguagePref::Pt => Lang::Pt.native_name().to_owned(),
            }
        };
        let mut chosen = self.settings.language;
        egui::ComboBox::from_id_salt("language-picker")
            .width(ui.available_width())
            .selected_text(RichText::new(label(chosen)).size(12.5))
            .show_ui(ui, |ui| {
                for pref in LanguagePref::ALL {
                    ui.selectable_value(&mut chosen, pref, label(pref));
                }
            });
        let changed = chosen != self.settings.language;
        self.settings.language = chosen;
        changed
    }

    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        if link(ui, tr(lang, Key::Back), theme::MUTED).clicked() {
            self.page = Page::Main;
        }
        ui.label(RichText::new(tr(lang, Key::Settings)).size(18.0).strong());
        ui.add_space(4.0);

        let mut changed = false;

        section(ui, tr(self.lang(), Key::LanguageSection));
        if self.language_row(ui) {
            changed = true;
        }

        section(ui, tr(lang, Key::SectionVideo));
        ui.horizontal(|ui| {
            let w = (ui.available_width() - ui.spacing().item_spacing.x * 2.0) / 3.0;
            for fps in FPS_CHOICES {
                if widgets::pill(ui, &format!("{fps} fps"), self.settings.fps == fps, w).clicked() {
                    self.settings.fps = fps;
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            let w = (ui.available_width() - ui.spacing().item_spacing.x * 3.0) / 4.0;
            for (codec, label) in [(VideoCodec::H264, "H.264"), (VideoCodec::Hevc, "HEVC")] {
                if widgets::pill(ui, label, self.settings.codec == codec, w).clicked() {
                    self.settings.codec = codec;
                    changed = true;
                }
            }
            for (container, label) in [(Container::Mp4, "MP4"), (Container::Mov, "MOV")] {
                if widgets::pill(ui, label, self.settings.container == container, w).clicked() {
                    self.settings.container = container;
                    changed = true;
                }
            }
        });
        let half = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        if widgets::toggle(
            ui,
            Icon::Area,
            tr(lang, Key::ShowCursor),
            self.settings.show_cursor,
            half * 2.0,
        )
        .clicked()
        {
            self.settings.show_cursor = !self.settings.show_cursor;
            changed = true;
        }
        if widgets::toggle(
            ui,
            Icon::Window,
            tr(lang, Key::HideWindowWhileRecording),
            self.settings.hide_window_while_recording,
            half * 2.0,
        )
        .clicked()
        {
            self.settings.hide_window_while_recording = !self.settings.hide_window_while_recording;
            changed = true;
        }
        ui.label(
            RichText::new(tr(lang, Key::HideWindowNote))
                .size(10.5)
                .color(theme::MUTED),
        );

        section(ui, tr(lang, Key::Webcam));
        if self.webcam.settings_ui(ui, &mut self.settings.webcam, lang) {
            changed = true;
        }

        section(ui, tr(lang, Key::SectionDestination));
        ui.label(
            RichText::new(truncate(&self.out_dir().display().to_string(), 42))
                .size(11.5)
                .color(theme::MUTED),
        );
        ui.horizontal(|ui| {
            if link(ui, tr(lang, Key::ChangeEllipsis), theme::ACCENT).clicked() {
                if let Some(dir) = rfd::FileDialog::new()
                    .set_directory(self.out_dir())
                    .pick_folder()
                {
                    self.settings.output_dir = Some(dir);
                    changed = true;
                }
            }
            if self.settings.output_dir.is_some()
                && link(ui, tr(lang, Key::Reset), theme::MUTED).clicked()
            {
                self.settings.output_dir = None;
                changed = true;
            }
        });

        section(ui, tr(lang, Key::SectionHotkeys));
        let mut hk = self.settings.hotkeys.clone();
        ui.horizontal(|ui| {
            let w = (ui.available_width() - ui.spacing().item_spacing.x * 3.0) / 4.0;
            for (flag, label) in [
                (&mut hk.ctrl, "Ctrl"),
                (&mut hk.alt, "Opt"),
                (&mut hk.shift, "Shift"),
                (&mut hk.cmd, "Cmd"),
            ] {
                if widgets::pill(ui, label, *flag, w).clicked() {
                    *flag = !*flag;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(lang, Key::HotkeyRecordStop))
                    .size(12.0)
                    .color(theme::MUTED),
            );
            key_picker(ui, "rec-key", &mut hk.record_key);
            ui.label(
                RichText::new(tr(lang, Key::Pause))
                    .size(12.0)
                    .color(theme::MUTED),
            );
            key_picker(ui, "pause-key", &mut hk.pause_key);
        });
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(lang, Key::HotkeyToggleWebcam))
                    .size(12.0)
                    .color(theme::MUTED),
            );
            key_picker(ui, "pip-key", &mut hk.pip_key);
        });
        if hk != self.settings.hotkeys {
            match hk.validate() {
                Ok(()) => self.apply_hotkeys(hk),
                Err(e) => self.settings_note = tr(self.lang(), hotkey_error_key(e)).to_owned(),
            }
        }

        ui.add_space(4.0);
        if link(ui, tr(lang, Key::ResetAll), theme::MUTED).clicked() {
            let defaults = Settings::default();
            let hk = defaults.hotkeys.clone();
            self.settings = Settings {
                hotkeys: self.settings.hotkeys.clone(),
                ..defaults
            };
            self.apply_hotkeys(hk);
            changed = true;
        }
        if !self.settings_note.is_empty() {
            ui.label(
                RichText::new(&self.settings_note)
                    .size(11.5)
                    .color(theme::ACCENT),
            );
        }
        if changed {
            self.persist();
        }
    }

    fn idle_ui(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        self.mode_chips(ui);
        match self.mode {
            Mode::Area => self.area_row(ui),
            Mode::Window => self.window_row(ui),
            Mode::Screen => {}
        }

        let audio_on = self.settings.system_audio || self.settings.microphone;
        let full = ui.available_width();
        if widgets::toggle(ui, Icon::Speaker, tr(lang, Key::Audio), audio_on, full).clicked() {
            let (now, remembered) = toggle_audio(
                (self.settings.system_audio, self.settings.microphone),
                self.audio_memory,
            );
            (self.settings.system_audio, self.settings.microphone) = now;
            self.audio_memory = remembered;
            self.persist();
            if self.settings.microphone {
                self.recorder.send(Cmd::ListMicrophones);
                self.mics_polled = Instant::now();
            }
            // El resto del panel cambia en este mismo frame y la ventana tiene
            // que seguirlo: pedimos otro repintado en vez de esperar un evento.
            ui.ctx().request_repaint();
        }
        // Con el audio apagado no hay nada que elegir: se ocultan las fuentes.
        // Se relee acá, DESPUÉS del clic, para que este frame ya dibuje lo nuevo.
        let audio_on = self.settings.system_audio || self.settings.microphone;
        if audio_on {
            let half = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            ui.horizontal(|ui| {
                if widgets::toggle(
                    ui,
                    Icon::Speaker,
                    tr(lang, Key::AudioSystem),
                    self.settings.system_audio,
                    half,
                )
                .clicked()
                {
                    self.settings.system_audio = !self.settings.system_audio;
                    self.persist();
                }
                if widgets::toggle(
                    ui,
                    Icon::Mic,
                    tr(lang, Key::AudioMicrophone),
                    self.settings.microphone,
                    half,
                )
                .clicked()
                {
                    self.settings.microphone = !self.settings.microphone;
                    self.persist();
                    if self.settings.microphone {
                        // Lista fresca al activarlo: puede que hayas enchufado algo antes.
                        self.recorder.send(Cmd::ListMicrophones);
                        self.mics_polled = Instant::now();
                    }
                }
            });
            if self.settings.microphone {
                self.microphone_row(ui);
            }
        }

        // Mismo interruptor que en Ajustes, pero a mano: es algo que se enciende
        // y apaga seguido, y la cámara prendida deja el punto verde del sistema.
        let full = ui.available_width();
        let cam_label = tr(lang, Key::Webcam);
        if widgets::toggle(
            ui,
            Icon::Camera,
            cam_label,
            self.settings.webcam.enabled,
            full,
        )
        .clicked()
        {
            self.settings.webcam.enabled = !self.settings.webcam.enabled;
            self.persist();
            ui.ctx().request_repaint();
        }
        if self.settings.webcam.enabled && !self.webcam.is_active() {
            ui.label(
                RichText::new(tr(lang, Key::WebcamOnlyWhileRecording))
                    .size(10.5)
                    .color(theme::MUTED),
            );
        }

        self.delay_row(ui);

        if self.webcam.is_active() {
            ui.horizontal(|ui| {
                self.webcam
                    .preview(ui, 56.0, self.settings.webcam.shape, lang);
                ui.vertical(|ui| {
                    ui.label(RichText::new(tr(lang, Key::WebcamActive)).size(12.5));
                    let hint = if self.webcam.is_visible() {
                        tr(lang, Key::WebcamWillShow)
                    } else {
                        tr(lang, Key::WebcamHiddenInVideo)
                    };
                    ui.label(RichText::new(hint).size(11.0).color(theme::MUTED));
                });
            });
        }

        let problems = permission_ui::problems(
            &self.perms,
            self.settings.microphone,
            self.settings.webcam.enabled,
        );
        for problem in &problems {
            ui.add_space(4.0);
            ui.label(
                RichText::new(problem.message(lang))
                    .size(11.5)
                    .color(theme::TEXT),
            );
            if link(ui, tr(lang, Key::OpenSystemSettings), theme::ACCENT).clicked() {
                permission_ui::open_settings(*problem);
            }
        }
        let blocked = problems.iter().any(|p| p.blocks_recording());

        ui.add_space(2.0);
        let busy = matches!(self.status, Status::Starting | Status::Countdown);
        let label = if busy {
            tr(lang, Key::Starting)
        } else {
            tr(lang, Key::Record)
        };
        if widgets::record_button(ui, label, !busy && !blocked).clicked() {
            self.begin_start();
        }
    }

    fn countdown_ui(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        let remaining = self
            .countdown_deadline
            .map(|d| d.saturating_duration_since(Instant::now()))
            .unwrap_or_default();
        let n = remaining.as_secs_f32().ceil() as u32;

        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            ui.label(
                RichText::new(n.to_string())
                    .size(68.0)
                    .strong()
                    .color(theme::ACCENT),
            );
            ui.label(
                RichText::new(tr(lang, Key::CountdownStarts))
                    .size(12.0)
                    .color(theme::MUTED),
            );
            ui.add_space(10.0);
            if self.webcam.is_active() {
                // Para ver cómo salís antes de que empiece.
                self.webcam
                    .preview(ui, 96.0, self.settings.webcam.shape, lang);
                ui.add_space(10.0);
            }
            if widgets::round_button(ui, Icon::Close, 40.0, false)
                .on_hover_text(tr(lang, Key::Cancel))
                .clicked()
            {
                self.cancel_countdown();
            }
        });
    }

    fn recording_ui(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang();
        let stopping = self.status == Status::Stopping;
        let paused = self.status == Status::Paused;

        ui.vertical_centered(|ui| {
            ui.add_space(4.0);
            ui.label(
                RichText::new(format_duration(self.recorder.elapsed()))
                    .size(38.0)
                    .monospace()
                    .color(if paused { theme::MUTED } else { theme::TEXT }),
            );
            let (status, color) = match self.status {
                Status::Stopping => (tr(lang, Key::Saving), theme::MUTED),
                Status::Paused => (tr(lang, Key::Paused), theme::MUTED),
                _ => (tr(lang, Key::Recording), theme::ACCENT),
            };
            ui.label(RichText::new(status).size(12.0).color(color));
            if self.webcam.is_active() {
                ui.add_space(6.0);
                self.webcam
                    .preview(ui, 64.0, self.settings.webcam.shape, lang);
            }
            ui.add_space(8.0);

            let d = 44.0;
            let gap = ui.spacing().item_spacing.x;
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - (d * 2.0 + gap)) / 2.0);
                ui.add_enabled_ui(!stopping, |ui| {
                    let icon = if paused { Icon::Play } else { Icon::Pause };
                    if widgets::round_button(ui, icon, d, false).clicked() {
                        self.toggle_pause();
                    }
                    if widgets::round_button(ui, Icon::Stop, d, true).clicked() {
                        self.stop();
                    }
                });
            });
        });
    }
}

impl eframe::App for GrabaloApp {
    /// Fondo transparente: lo necesita el overlay del selector. La ventana
    /// principal no se ve afectada porque su panel pinta un fondo opaco.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::TRANSPARENT.to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let lang = self.lang();
        self.drain_events();
        self.reconcile_camera();
        self.drain_tray(ctx);
        self.drain_hotkeys();
        self.tick_countdown(ctx);
        self.poll_microphones(ctx);
        self.poll_permissions(ctx);

        let recording = matches!(self.status, Status::Recording | Status::Paused);
        if let Some(tray) = &self.tray {
            // Solo el punto, sin texto: un ícono angosto tiene más chances de entrar
            // en una barra de menú llena. El cronómetro está en la mini barra.
            tray.sync(recording, self.status == Status::Paused, self.lang());
        }
        self.sync_window_visibility(ctx);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(18.0, 14.0)),
            )
            .show(ctx, |ui| {
                // El alto se mide con el cursor del layout (donde caería el próximo
                // widget), no con `min_rect`: este último se quedó inflado tras pasar
                // por Ajustes y la ventana no volvía a achicarse.
                let top = ui.cursor().top();
                // Espacio para los botones nativos de la ventana (semáforo).
                ui.add_space(20.0);

                if self.page == Page::Settings && self.status == Status::Idle {
                    self.settings_ui(ui);
                    self.dbg_min_rect = ui.min_rect().height() + PANEL_V_MARGIN;
                    self.measured_height = content_height(ui, top) + PANEL_V_MARGIN;
                    return;
                }
                self.page = Page::Main;

                match self.status {
                    Status::Countdown if self.settings.delay_secs > 0 => self.countdown_ui(ui),
                    Status::Idle | Status::Starting | Status::Countdown => self.idle_ui(ui),
                    Status::Recording | Status::Paused | Status::Stopping => self.recording_ui(ui),
                }

                if !self.message.is_empty() {
                    ui.label(RichText::new(&self.message).size(11.5).color(theme::MUTED));
                }
                if self.hotkeys.is_some() && self.status == Status::Idle {
                    let h = &self.settings.hotkeys;
                    let mut hint = trf(
                        lang,
                        Key::HintRecordPause,
                        &[
                            &hotkeys::describe(h, h.record_key),
                            &hotkeys::describe(h, h.pause_key),
                        ],
                    );
                    if self.webcam.is_active() {
                        hint.push_str(&trf(
                            lang,
                            Key::HintWebcamSuffix,
                            &[&hotkeys::describe(h, h.pip_key)],
                        ));
                    }
                    ui.label(RichText::new(hint).size(10.5).color(theme::MUTED));
                }
                if self.status == Status::Idle
                    && link(ui, tr(lang, Key::Settings), theme::MUTED).clicked()
                {
                    self.page = Page::Settings;
                }
                if self.status == Status::Idle && self.last_file.is_some() {
                    ui.horizontal(|ui| {
                        if link(ui, tr(lang, Key::ShowInFinder), theme::ACCENT).clicked() {
                            self.reveal_last_file();
                        }
                        if link(ui, tr(lang, Key::UploadToYoutube), theme::ACCENT).clicked() {
                            self.upload_to_youtube();
                        }
                        if link(ui, tr(lang, Key::OpenFolder), theme::MUTED).clicked() {
                            self.open_folder();
                        }
                    });
                }

                // El alto de la ventana sigue al contenido: agregar una fila no rompe nada.
                self.dbg_min_rect = ui.min_rect().height() + PANEL_V_MARGIN;
                self.measured_height = content_height(ui, top) + PANEL_V_MARGIN;
            });

        // Después de medir el contenido de ESTE frame: si se hiciera antes,
        // el cambio de tamaño esperaría a un repintado que nadie pide.
        self.fit_window(ctx);
        self.float_preview(ctx);
        self.mini_bar(ctx);

        self.drive_selector(ctx);

        // Mientras graba, repintamos para el cronómetro aunque nadie toque nada.
        if recording {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

/// ¿Debe estar la cámara encendida? Solo si el usuario quiere webcam en sus
/// grabaciones Y estamos en el tramo de grabar (cuenta regresiva incluida, para
/// que llegue el primer frame antes de empezar).
fn camera_needed(webcam_enabled: bool, status: Status) -> bool {
    webcam_enabled
        && matches!(
            status,
            Status::Countdown | Status::Starting | Status::Recording | Status::Paused
        )
}

/// Página de subida de YouTube Studio (pide iniciar sesión si hace falta).
const YOUTUBE_UPLOAD_URL: &str = "https://www.youtube.com/upload";

/// Nombre del archivo para mostrarlo al usuario.
fn file_label(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Mensaje al terminar. Avisa de lo que el usuario no se enteraría hasta
/// reproducir el archivo: audio pedido que no llegó, o fragmentos perdidos.
fn hotkey_error_key(e: HotkeyError) -> Key {
    match e {
        HotkeyError::NeedModifier => Key::HkNeedModifier,
        HotkeyError::LettersOnly => Key::HkLettersOnly,
        HotkeyError::Distinct => Key::HkDistinct,
    }
}

fn saved_message(lang: Lang, stats: Option<Stats>, want_system: bool, want_mic: bool) -> String {
    let Some(s) = stats else {
        return tr(lang, Key::Saved).into();
    };
    let mut text = trf(
        lang,
        Key::SavedWithSecs,
        &[&format!("{:.1}", s.duration.as_secs_f64())],
    );
    // ScreenCaptureKit no da error si el micrófono elegido no existe: simplemente
    // no entrega audio. Sin este aviso la grabación saldría muda sin que se note.
    if want_mic && s.mic_buffers == 0 {
        text.push_str(tr(lang, Key::WarnNoMic));
    }
    if want_system && s.audio_buffers == 0 {
        text.push_str(tr(lang, Key::WarnNoSystemAudio));
    }
    if s.audio_dropped > 0 {
        text.push_str(&trf(
            lang,
            Key::WarnDroppedAudio,
            &[&s.audio_dropped.to_string()],
        ));
    }
    text
}

fn webcam_config(w: &WebcamSettings) -> WebcamConfig {
    WebcamConfig {
        device_id: w.device_id.clone(),
        shape: w.shape,
        corner: w.corner,
        size_percent: w.size_percent(),
    }
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(title).size(11.0).color(theme::MUTED));
}

/// Selector A–Z para la tecla de un atajo.
fn key_picker(ui: &mut egui::Ui, id: &str, key: &mut char) {
    egui::ComboBox::from_id_salt(id)
        .width(44.0)
        .selected_text(key.to_string())
        .show_ui(ui, |ui| {
            for c in 'A'..='Z' {
                ui.selectable_value(key, c, c.to_string());
            }
        });
}

/// Texto clicable sin marco.
fn link(ui: &mut egui::Ui, text: &str, color: egui::Color32) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).size(11.5).color(color)).frame(false))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Recorta por caracteres (no bytes: hay acentos) y agrega "…".
fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_owned();
    }
    let kept: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

fn format_duration(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
}

fn default_output_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|d| d.video_dir().map(|v| v.join("grabalo")))
        .unwrap_or_else(|| PathBuf::from("grabalo-recordings"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_youtube_upload_url_is_https() {
        assert!(YOUTUBE_UPLOAD_URL.starts_with("https://www.youtube.com/"));
    }

    #[test]
    fn the_camera_is_only_on_while_recording() {
        for status in [
            Status::Countdown,
            Status::Starting,
            Status::Recording,
            Status::Paused,
        ] {
            assert!(camera_needed(true, status), "{status:?}");
        }
        for status in [Status::Idle, Status::Stopping] {
            assert!(!camera_needed(true, status), "{status:?}");
        }
    }

    #[test]
    fn without_the_webcam_option_the_camera_never_turns_on() {
        for status in [
            Status::Idle,
            Status::Countdown,
            Status::Recording,
            Status::Paused,
        ] {
            assert!(!camera_needed(false, status), "{status:?}");
        }
    }

    #[test]
    fn the_file_label_is_just_the_file_name() {
        let p = std::path::Path::new("/Users/x/Movies/grabalo/grabalo-2026-12-23_09-14-02.mp4");
        assert_eq!(file_label(p), "grabalo-2026-12-23_09-14-02.mp4");
        assert_eq!(file_label(std::path::Path::new("/")), "/");
    }

    #[test]
    fn a_window_that_shrank_content_is_resized_even_if_we_already_asked_before() {
        // Pedimos 300 antes; el sistema la dejó en 474. Hay que corregir.
        assert!(should_resize(Some(474.0), 300.0, 0));
    }

    #[test]
    fn a_window_already_at_the_target_is_left_alone() {
        assert!(!should_resize(Some(300.0), 300.0, 0));
        assert!(!should_resize(Some(300.9), 300.0, 0)); // dentro de la tolerancia
    }

    #[test]
    fn an_unknown_window_height_still_triggers_a_resize() {
        assert!(should_resize(None, 300.0, 0));
    }

    #[test]
    fn we_stop_insisting_when_the_system_keeps_refusing() {
        assert!(should_resize(Some(474.0), 300.0, MAX_FIT_ATTEMPTS - 1));
        assert!(!should_resize(Some(474.0), 300.0, MAX_FIT_ATTEMPTS));
    }

    fn stats(audio: u64, mic: u64, dropped: u64) -> Stats {
        Stats {
            audio_buffers: audio,
            mic_buffers: mic,
            audio_dropped: dropped,
            duration: Duration::from_secs(10),
            ..Stats::default()
        }
    }

    #[test]
    fn a_clean_recording_gets_no_warning() {
        let m = saved_message(Lang::Es, Some(stats(500, 900, 0)), true, true);
        assert_eq!(m, "Guardado · 10.0 s");
    }

    #[test]
    fn a_requested_microphone_that_delivered_nothing_is_called_out() {
        let m = saved_message(Lang::Es, Some(stats(500, 0, 0)), true, true);
        assert!(m.contains("no se grabó el micrófono"), "{m}");
        assert!(!m.contains("sistema"), "{m}");
    }

    #[test]
    fn silence_is_only_a_problem_for_sources_that_were_requested() {
        // Micrófono apagado en Ajustes: 0 buffers es lo esperado.
        assert_eq!(
            saved_message(Lang::Es, Some(stats(500, 0, 0)), true, false),
            "Guardado · 10.0 s"
        );
        let m = saved_message(Lang::Es, Some(stats(0, 900, 0)), true, true);
        assert!(m.contains("no se grabó el audio del sistema"), "{m}");
    }

    #[test]
    fn dropped_audio_is_reported_with_its_count() {
        let m = saved_message(Lang::Es, Some(stats(500, 900, 7)), true, true);
        assert!(m.contains("7 fragmentos"), "{m}");
    }

    #[test]
    fn missing_stats_still_confirms_the_save() {
        assert_eq!(saved_message(Lang::Es, None, true, true), "Guardado");
    }

    #[test]
    fn duration_formats_as_mm_ss() {
        assert_eq!(format_duration(Duration::from_secs(0)), "00:00");
        assert_eq!(format_duration(Duration::from_secs(75)), "01:15");
        assert_eq!(format_duration(Duration::from_secs(3_605)), "60:05");
    }

    #[test]
    fn timestamp_has_no_path_hostile_chars() {
        let t = timestamp();
        assert!(!t.contains(':') && !t.contains('/'));
    }

    #[test]
    fn truncate_leaves_short_text_alone() {
        assert_eq!(truncate("Safari", 30), "Safari");
    }

    #[test]
    fn truncate_cuts_by_chars_not_bytes() {
        // 'é' ocupa 2 bytes: cortar por bytes partiría el carácter y haría panic.
        let out = truncate("Configuración del sistema", 10);
        assert_eq!(out.chars().count(), 10);
        assert!(out.ends_with('…'));
    }

    #[test]
    fn delays_start_with_no_delay() {
        assert_eq!(DELAY_CHOICES[0], 0);
        assert!(DELAY_CHOICES.windows(2).all(|w| w[0] < w[1]));
    }
}
