//! The desktop shell: puts the parts together and exposes the engine to the UI.
//! Anything worth a test belongs in `potoa-engine` or `potoa-core` instead.

mod backend;
mod commands;
mod log;
mod photo_protocol;
mod window;

use tauri::{Manager, RunEvent};

pub fn run() {
    let api = commands::api();
    let app = tauri::Builder::default()
        // Must be first: a second start only brings the first window to the front.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| window::focus(app)))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(api.invoke_handler())
        .register_asynchronous_uri_scheme_protocol("photo", photo_protocol::answer)
        .setup(move |app| {
            api.mount_events(app)?;
            let folders = backend::Folders::of(app.handle())?;
            log::start(&folders.data)?;
            app.manage(backend::Backend::start(app.handle(), &folders));
            window::open(app.handle(), &folders.data)?;
            Ok(())
        })
        .build(tauri::generate_context!());

    match app {
        Ok(app) => app.run(|_, event| {
            if let RunEvent::Exit = event {
                tracing::info!("exit");
            }
        }),
        Err(error) => tracing::error!(%error, "could not start"),
    }
}
