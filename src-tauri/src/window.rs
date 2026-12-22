use std::path::Path;

use potoa_engine::Event;
use tauri::{
    AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    webview::NewWindowResponse,
};
use tauri_specta::Event as _;

use crate::{backend::Backend, commands::AppEvent};

const LABEL: &str = "main";

/// The first line repeats wry's defaults, which are lost when arguments are given. The
/// rest keeps the browser engine off the internet: the app loads nothing from outside.
/// Edge's account component ignores it, see ARCHITECTURE.md 10.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
    --disable-background-networking --disable-component-update --disable-domain-reliability --no-pings \
    --proxy-server=http://127.0.0.1:9 --proxy-bypass-list=localhost;*.localhost";

pub fn open(app: &AppHandle, data: &Path) -> tauri::Result<()> {
    let title = app.config().product_name.clone().unwrap_or_default();
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
        .title(title)
        .inner_size(1280.0, 800.0)
        .min_inner_size(1024.0, 700.0)
        .data_directory(data.join("webview"))
        .additional_browser_args(BROWSER_ARGS)
        // Leaves no browsing data on disk. The app keeps its state in the database.
        .incognito(true)
        .general_autofill_enabled(false)
        .on_navigation(|url| {
            url.host_str()
                .is_some_and(|host| ["localhost", "tauri.localhost"].contains(&host))
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .build()?;

    let app = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event
            && app.state::<Backend>().is_working()
        {
            api.prevent_close();
            if let Err(error) = AppEvent(Event::CloseRequested).emit(&app) {
                tracing::error!(%error, "close request was not delivered");
            }
        }
    });
    Ok(())
}

pub fn focus(app: &AppHandle) {
    let bring = |window: WebviewWindow| window.unminimize().and_then(|()| window.set_focus());
    if let Some(Err(error)) = app.get_webview_window(LABEL).map(bring) {
        tracing::warn!(%error, "could not focus the window");
    }
}
