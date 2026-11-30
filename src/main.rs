mod config;
mod outline;
mod vault;
mod workspace;

use std::path::PathBuf;

use gpui::{App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use workspace::Workspace;

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let vault = arguments.next();
    if vault
        .as_deref()
        .is_some_and(|arg| arg == "--help" || arg == "-h")
    {
        println!("Usage: twome [VAULT_FOLDER]");
        return;
    }
    if arguments.next().is_some() {
        eprintln!("Usage: twome [VAULT_FOLDER]");
        std::process::exit(2);
    }
    let vault = vault.map(PathBuf::from);

    gpui_platform::application()
        .with_assets(ely_core::Assets)
        .run(move |cx: &mut App| {
            if let Err(error) = ely_core::init(cx) {
                eprintln!("Start Twome: {error:#}");
                cx.quit();
                return;
            }
            let bounds = Bounds::centered(None, size(px(1240.), px(810.)), cx);
            let window = cx.open_window(
                WindowOptions {
                    titlebar: Some(TitlebarOptions {
                        title: Some("Twome".into()),
                        ..Default::default()
                    }),
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(570.), px(510.))),
                    app_id: Some("org.twome.Twome".into()),
                    ..Default::default()
                },
                move |window, cx| cx.new(|cx| Workspace::new(vault, window, cx)),
            );
            if let Err(error) = window {
                eprintln!("Open Twome: {error:#}");
                cx.quit();
                return;
            }
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
}
