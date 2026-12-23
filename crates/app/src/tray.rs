//! Ícono y menú de la barra de menú.

use std::cell::Cell;
use std::sync::mpsc::{self, Receiver};

use grabalo_core::i18n::{tr, Key, Lang};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    Record,
    TogglePause,
    Stop,
    OpenFolder,
    Quit,
}

pub struct Tray {
    // Si se suelta, el ícono desaparece de la barra.
    _icon: TrayIcon,
    show: MenuItem,
    record: MenuItem,
    pause: MenuItem,
    stop: MenuItem,
    folder: MenuItem,
    quit: MenuItem,
    /// Último (grabando, pausado, idioma) aplicado: evita rehacer el menú y el
    /// ícono en cada repintado.
    applied: Cell<Option<(bool, bool, Lang)>>,
    pub actions: Receiver<TrayAction>,
}

impl Tray {
    /// `wake` despierta el loop de egui cuando el usuario toca el menú.
    pub fn new(lang: Lang, wake: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let show = MenuItem::new(tr(lang, Key::TrayShow), true, None);
        let record = MenuItem::new(tr(lang, Key::TrayRecordScreen), true, None);
        let pause = MenuItem::new(tr(lang, Key::Pause), false, None);
        let stop = MenuItem::new(tr(lang, Key::Stop), false, None);
        let folder = MenuItem::new(tr(lang, Key::TrayOpenRecordings), true, None);
        let quit = MenuItem::new(tr(lang, Key::TrayQuit), true, None);

        let menu = Menu::new();
        menu.append_items(&[
            &show,
            &PredefinedMenuItem::separator(),
            &record,
            &pause,
            &stop,
            &PredefinedMenuItem::separator(),
            &folder,
            &PredefinedMenuItem::separator(),
            &quit,
        ])
        .map_err(|e| e.to_string())?;

        let ids = [
            (show.id().clone(), TrayAction::ShowWindow),
            (record.id().clone(), TrayAction::Record),
            (pause.id().clone(), TrayAction::TogglePause),
            (stop.id().clone(), TrayAction::Stop),
            (folder.id().clone(), TrayAction::OpenFolder),
            (quit.id().clone(), TrayAction::Quit),
        ];

        // Con un handler registrado, muda NO encola en su canal global: reenviamos
        // nosotros a un canal propio y despertamos a egui.
        let (tx, actions) = mpsc::channel();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if let Some((_, action)) = ids.iter().find(|(id, _)| *id == event.id) {
                let _ = tx.send(*action);
                wake();
            }
        }));

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("grabalo")
            .with_icon(dot_icon(false)?)
            .build()
            .map_err(|e| e.to_string())?;

        Ok(Self {
            _icon: icon,
            show,
            record,
            pause,
            stop,
            folder,
            quit,
            applied: Cell::new(None),
            actions,
        })
    }

    /// Habilita/deshabilita los ítems, traduce sus textos y cambia el ícono
    /// según el estado. Si el usuario cambia de idioma en Ajustes, el menú se
    /// actualiza en el acto.
    pub fn sync(&self, recording: bool, paused: bool, lang: Lang) {
        if self.applied.get() == Some((recording, paused, lang)) {
            return;
        }
        self.applied.set(Some((recording, paused, lang)));
        self.show.set_text(tr(lang, Key::TrayShow));
        self.record.set_text(tr(lang, Key::TrayRecordScreen));
        self.folder.set_text(tr(lang, Key::TrayOpenRecordings));
        self.quit.set_text(tr(lang, Key::TrayQuit));
        self.record.set_enabled(!recording);
        self.pause.set_enabled(recording);
        self.pause
            .set_text(tr(lang, if paused { Key::Resume } else { Key::Pause }));
        self.stop.set_text(tr(lang, Key::Stop));
        self.stop.set_enabled(recording);
        if let Ok(icon) = dot_icon(recording && !paused) {
            let _ = self._icon.set_icon(Some(icon));
        }
    }
}

/// Ícono generado en código (un punto): gris en reposo, rojo grabando.
/// Sin assets externos para no depender de archivos ni copiar arte ajeno.
fn dot_icon(active: bool) -> Result<Icon, String> {
    const SIZE: u32 = 32;
    let (r, g, b) = if active {
        (230, 40, 40)
    } else {
        (140, 140, 140)
    };
    let c = (SIZE as f32 - 1.0) / 2.0;
    let radius = SIZE as f32 / 2.0 - 3.0;

    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            // Borde suavizado de 1px.
            let a = (radius + 0.5 - d).clamp(0.0, 1.0);
            rgba.extend_from_slice(&[r, g, b, (a * 255.0) as u8]);
        }
    }
    Icon::from_rgba(rgba, SIZE, SIZE).map_err(|e| e.to_string())
}
