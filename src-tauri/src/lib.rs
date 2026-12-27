use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

mod google;

fn data_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("Qweek"))
}

fn data_file(app: &AppHandle) -> PathBuf {
    data_dir(app).join("qweek-data.json")
}

fn backup_file(app: &AppHandle) -> PathBuf {
    data_dir(app).join("qweek-data.bak.json")
}

#[tauri::command]
fn qweek_load_data(app: AppHandle) -> Option<Value> {
    let path = data_file(&app);
    let raw = fs::read_to_string(&path).ok().or_else(|| {
        // Automatic fallback to backup if primary file is unreadable
        fs::read_to_string(backup_file(&app)).ok()
    })?;
    serde_json::from_str::<Value>(&raw).ok()
}

#[tauri::command]
fn qweek_save_data(app: AppHandle, data: Value) -> Result<Value, String> {
    let dir = data_dir(&app);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let target = data_file(&app);
    let backup = backup_file(&app);
    let tmp = dir.join("qweek-data.json.tmp");

    let serialized = serde_json::to_string(&data).map_err(|e| e.to_string())?;
    fs::write(&tmp, serialized.as_bytes()).map_err(|e| e.to_string())?;

    if target.exists() {
        let _ = fs::copy(&target, &backup);
    }
    fs::rename(&tmp, &target).map_err(|e| e.to_string())?;

    Ok(json!({ "ok": true, "path": target.to_string_lossy() }))
}

#[tauri::command]
fn qweek_data_path(app: AppHandle) -> String {
    data_file(&app).to_string_lossy().to_string()
}

#[tauri::command]
fn qweek_reveal_data_folder(app: AppHandle) -> Result<(), String> {
    let dir = data_dir(&app);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn qweek_export_file(
    app: AppHandle,
    default_name: String,
    contents: String,
    extension: String,
) -> Result<Option<String>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let label = extension.to_uppercase();
    app.dialog()
        .file()
        .set_file_name(&default_name)
        .add_filter(&label, &[extension.as_str()])
        .save_file(move |picked| {
            let _ = tx.send(picked);
        });
    let Some(file_path) = rx.await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let path_str = file_path.to_string();
    fs::write(&path_str, contents.as_bytes()).map_err(|e| e.to_string())?;
    Ok(Some(path_str))
}

#[tauri::command]
async fn qweek_import_file(
    app: AppHandle,
    extension: String,
) -> Result<Option<String>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let label = extension.to_uppercase();
    app.dialog()
        .file()
        .add_filter(&label, &[extension.as_str()])
        .pick_file(move |picked| {
            let _ = tx.send(picked);
        });
    let Some(file_path) = rx.await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let contents = fs::read_to_string(file_path.to_string()).map_err(|e| e.to_string())?;
    Ok(Some(contents))
}

#[tauri::command]
fn qweek_show_window(window: tauri::WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}

#[tauri::command]
fn qweek_google_get_status(app: AppHandle) -> Value {
    google::get_status(&app)
}

#[tauri::command]
fn qweek_google_save_credentials(
    app: AppHandle,
    client_id: String,
    client_secret: Option<String>,
) -> Result<Value, String> {
    google::save_credentials(&app, client_id, client_secret.unwrap_or_default())
}

#[tauri::command]
async fn qweek_google_connect(
    app: AppHandle,
    client_id: Option<String>,
    client_secret: Option<String>,
) -> Result<Value, String> {
    google::connect_oauth(app, client_id, client_secret).await
}

#[tauri::command]
fn qweek_google_disconnect(app: AppHandle) -> Result<Value, String> {
    google::disconnect(&app)
}

#[tauri::command]
async fn qweek_google_sync(app: AppHandle) -> Result<Value, String> {
    google::sync_events(&app).await
}

#[tauri::command]
async fn qweek_google_push(app: AppHandle, payload: Value) -> Result<Value, String> {
    google::push_event(&app, payload).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "windows")]
    if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "--disable-features=msWebOOUI,msPdfOOUI,MediaRouter,HardwareMediaKeyHandling",
        );
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Safety fallback: ensure window shows even if JS fails to signal readiness
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1200));
                if let Some(win) = handle.get_webview_window("main") {
                    if !win.is_visible().unwrap_or(true) {
                        let _ = win.show();
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            qweek_load_data,
            qweek_save_data,
            qweek_data_path,
            qweek_reveal_data_folder,
            qweek_export_file,
            qweek_import_file,
            qweek_show_window,
            qweek_google_get_status,
            qweek_google_save_credentials,
            qweek_google_connect,
            qweek_google_disconnect,
            qweek_google_sync,
            qweek_google_push,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Qweek");
}
