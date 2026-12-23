//! Ícono y menú de la barra de menú.

use std::cell::Cell;
use std::sync::mpsc::{self, Receiver};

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
    record: MenuItem,
    pause: MenuItem,
    stop: MenuItem,
    /// Último (grabando, pausado) aplicado: evita rehacer el ícono en cada repintado.
    applied: Cell<Option<(bool, bool)>>,
    pub actions: Receiver<TrayAction>,
}

impl Tray {
    /// `wake` despierta el loop de egui cuando el usuario toca el menú.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let show = MenuItem::new("Mostrar Grabalo", true, None);
        let record = MenuItem::new("Grabar pantalla", true, None);
        let pause = MenuItem::new("Pausar", false, None);
        let stop = MenuItem::new("Detener", false, None);
        let folder = MenuItem::new("Abrir carpeta de grabaciones", true, None);
        let quit = MenuItem::new("Salir", true, None);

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
            record,
            pause,
            stop,
            applied: Cell::new(None),
            actions,
        })
    }

    /// Habilita/deshabilita los ítems y cambia el ícono según el estado.
    pub fn sync(&self, recording: bool, paused: bool) {
        if self.applied.get() == Some((recording, paused)) {
            return;
        }
        self.applied.set(Some((recording, paused)));
        self.record.set_enabled(!recording);
        self.pause.set_enabled(recording);
        self.pause
            .set_text(if paused { "Reanudar" } else { "Pausar" });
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
