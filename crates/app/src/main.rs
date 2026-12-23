mod app;
mod geometry;
mod hotkeys;
mod minibar;
mod overlay;
mod permission_ui;
mod recorder;
mod store;
mod theme;
mod tray;
mod webcam_ui;
mod widgets;

/// Los logs del motor (`tracing`) no van a ningún lado si nadie los recoge:
/// sin esto un fallo en una app empaquetada es imposible de diagnosticar.
/// Nivel por defecto `info`; se cambia con `RUST_LOG`.
fn init_logging() {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .try_init();
}

fn main() -> eframe::Result {
    init_logging();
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
