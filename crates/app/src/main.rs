mod app;
mod geometry;
mod hotkeys;
mod overlay;
mod recorder;
mod store;
mod theme;
mod tray;
mod webcam_ui;
mod widgets;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("grabalo")
            .with_inner_size([app::WINDOW_WIDTH, 236.0])
            .with_resizable(false)
            .with_transparent(true)
            // Estilo macOS minimalista: el contenido llega hasta arriba y
            // solo quedan los botones nativos del semáforo.
            .with_fullsize_content_view(true)
            .with_title_shown(false)
            .with_titlebar_shown(false)
            .with_minimize_button(false)
            .with_maximize_button(false),
        ..Default::default()
    };

    eframe::run_native(
        "grabalo",
        options,
        Box::new(|cc| Ok(Box::new(app::GrabaloApp::new(cc)))),
    )
}
