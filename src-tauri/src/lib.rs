mod android_sync;
mod commands;
mod detect;
mod jobs;
mod open_files;
mod presets;
mod probe;
mod proc;
mod progress;
mod resources;
mod runner;
mod settings;
mod state;
mod updater;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            open_files::queue(app, open_files::from_args(args));
            open_files::focus_main_window(app);
        }));
    }
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let stored = settings::load(app.handle());
            let initial_theme = stored.theme;
            let mut state = state::AppState::new(stored);
            state.settings_path = settings::settings_path(app.handle());

            if let Ok(cache_dir) = app.handle().path().app_cache_dir() {
                android_sync::cleanup_stale_cache(&cache_dir);
                if let Some(lang) = android_sync::load_saved_lang(&cache_dir) {
                    *state.ui_lang.lock().unwrap() = lang;
                }
                if let Some(caps) = resources::load_device_caps(&cache_dir) {
                    *state.device_caps.write().unwrap() = Some(caps);
                }
                *state.app_cache_dir.lock().unwrap() = Some(cache_dir);
            }
            app.manage(state);

            #[cfg(target_os = "android")]
            commands::start_android_cancel_watcher(app.handle().clone());

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if let Some(win) = app.get_webview_window("main") {
                match initial_theme {
                    settings::ThemeMode::Dark => {
                        let _ = win.set_theme(Some(tauri::Theme::Dark));
                    }
                    settings::ThemeMode::Light => {
                        let _ = win.set_theme(Some(tauri::Theme::Light));
                    }
                    settings::ThemeMode::System => {}
                }
            }

            #[cfg(any(target_os = "android", target_os = "ios"))]
            let _ = initial_theme;

            open_files::queue(app.handle(), open_files::from_args(std::env::args()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::detect_ffmpeg,
            commands::redetect_ffmpeg,
            commands::enqueue_files,
            commands::start_jobs,
            commands::begin_imports,
            commands::get_jobs,
            commands::get_resource_status,
            commands::set_queue_paused,
            commands::get_queue_paused,
            commands::take_recovery_jobs,
            commands::set_ready_preset,
            commands::set_ready_config,
            commands::set_ui_lang,
            commands::should_autostart,
            commands::take_pending_open,
            commands::cancel_job,
            commands::retry_job,
            commands::remove_job,
            commands::clear_finished_jobs,
            commands::get_settings,
            commands::update_settings,
            commands::get_default_output_dir,
            commands::get_app_version,
            commands::check_for_update,
            commands::download_and_install_update,
            commands::reveal_path,
            commands::save_output_to_uri,
            commands::save_output_to_path,
            commands::get_thumbnail,
            commands::prepare_preview,
            commands::video_preview,
            commands::cancel_preview,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if let tauri::RunEvent::Opened { urls } = &event {
            let paths = urls
                .iter()
                .filter_map(|url| url.to_file_path().ok())
                .map(|path| path.to_string_lossy().into_owned())
                .collect();
            open_files::queue(app_handle, paths);
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        let _ = (app_handle, event);
    });
}
