mod app;
mod glyph_data;
mod glyphs;
mod graph;
mod graph_ui;
mod headless;
mod main_window;
mod model;
mod palettes;
mod screen;
mod screens;
mod theme;
mod widgets;

pub fn run() {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none() {
        headless::run();
        return;
    }
    let result = iced::daemon(app::App::boot, app::App::update, app::App::view)
        .title(app::App::title)
        .theme(app::App::theme)
        .subscription(app::App::subscription)
        .font(widgets::FONTS[0])
        .font(widgets::FONTS[1])
        .font(widgets::FONTS[2])
        .font(widgets::FONTS[3])
        .font(widgets::FONTS[4])
        .default_font(widgets::SANS)
        .antialiasing(crate::ui::controller::smooth_edges())
        .run();
    if let Err(error) = result {
        log::error!("The window system failed: {error}");
    }
}
