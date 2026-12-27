#![recursion_limit = "512"]
#![windows_subsystem = "windows"]

mod app;
mod look;
mod recycle;
mod settings;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

fn main() {
    gpui_kit::application().with_assets(look::Assets).run(|cx| {
        gpui_kit::init(cx);
        look::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1040.), px(720.)), cx)),
            window_min_size: Some(size(px(860.), px(600.))),
            show: !cfg!(feature = "driver"),
            focus: !cfg!(feature = "driver"),
            ..TitleBar::window_options()
        };
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        gpui_kit::open_window(options, cx, |window, cx| {
            window.set_window_title("Diskos");
            cx.new(|cx| app::Diskos::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
