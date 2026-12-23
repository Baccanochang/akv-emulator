#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use akv_server::{Entry, Server, Vault, directory, port};
use serde_json::{Value, json};
use tauri::Manager;
use tauri::State;
use tokio::sync::Mutex;

struct App {
    vault: Vault,
    port: u16,
    server: Mutex<Option<Server>>,
}

#[tauri::command]
async fn service(app: State<'_, App>, running: Option<bool>) -> Result<Value, String> {
    let mut guard = app.server.lock().await;
    if guard.as_ref().is_some_and(|s| s.task.is_finished()) {
        guard.take();
    }
    match running {
        Some(true) if guard.is_none() => {
            *guard = Some(
                Server::start(app.vault.clone(), app.port)
                    .await
                    .map_err(|e| e.to_string())?,
            );
        }
        Some(false) => {
            if let Some(server) = guard.take() {
                server.stop().await;
            }
        }
        _ => {}
    }
    Ok(
        json!({"running":guard.is_some(),"port":app.port,"dir":directory().map_err(|e|e.to_string())?}),
    )
}

#[tauri::command]
fn list(app: State<App>, name: Option<String>) -> Result<Vec<Entry>, String> {
    app.vault
        .list(name.as_deref())
        .map_err(|e| e.message().to_string())
}
#[tauri::command]
fn reveal(app: State<App>, name: String, version: String) -> Result<Option<String>, String> {
    app.vault
        .read(&name, Some(&version), false)
        .map(|r| r.value)
        .map_err(|e| e.message().to_string())
}
#[tauri::command]
fn save(app: State<App>, name: String, value: String) -> Result<(), String> {
    app.vault
        .put(&name, &value)
        .map(|_| ())
        .map_err(|e| e.message().to_string())
}
#[tauri::command]
fn purge(app: State<App>, name: String) -> Result<(), String> {
    app.vault.purge(&name).map_err(|e| e.message().to_string())
}
#[tauri::command]
fn recycle(app: State<App>, name: String, deleted: bool) -> Result<(), String> {
    app.vault
        .toggle(&name, deleted)
        .map(|_| ())
        .map_err(|e| e.message().to_string())
}
#[tauri::command]
async fn keys(app: State<'_, App>, action: String, body: Value) -> Result<Value, String> {
    let vault = app.vault.clone();
    let port = app.port;
    tokio::task::spawn_blocking(move || vault.key_command(&action, &body, port))
        .await
        .map_err(|_| "后台任务失败".to_string())?
        .map_err(|e| e.message().to_string())
}
#[tauri::command]
async fn certificates(app: State<'_, App>, action: String, body: Value) -> Result<Value, String> {
    let vault = app.vault.clone();
    let port = app.port;
    tokio::task::spawn_blocking(move || vault.certificate_command(&action, &body, port))
        .await
        .map_err(|_| "证书任务失败".to_string())?
        .map_err(|e| e.message().to_string())
}
#[tauri::command]
fn minimize(window: tauri::WebviewWindow) -> Result<(), String> {
    window.hide().map_err(|e| e.to_string())
}

#[tauri::command]
fn trust(action: String, fingerprint: Option<String>) -> Result<Value, String> {
    use sha1::{Digest, Sha1};
    let path = directory()
        .map_err(|e| e.to_string())?
        .join("localhost.pem");
    let pem =
        pem::parse(std::fs::read(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let id = format!("{:X}", Sha1::digest(pem.contents()));
    if action != "status" && fingerprint.as_ref() != Some(&id) {
        return Err("指纹已变化，请重新检查".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let exe = std::path::PathBuf::from(
            std::env::var_os("SystemRoot").ok_or("SystemRoot unavailable")?,
        )
        .join("System32/certutil.exe");
        let run = |args: &[&str]| {
            std::process::Command::new(&exe)
                .args(args)
                .creation_flags(0x08000000)
                .output()
                .map_err(|e| e.to_string())
        };
        let result = match action.as_str() {
            "install" => Some(run(&[
                "-user",
                "-addstore",
                "Root",
                path.to_str().ok_or("证书路径无效")?,
            ])?),
            "remove" => Some(run(&["-user", "-delstore", "Root", &id])?),
            "status" => None,
            _ => return Err("未知操作".into()),
        };
        if result.is_some_and(|v| !v.status.success()) {
            return Err("系统未完成证书操作".into());
        }
        let installed = run(&["-user", "-store", "Root", &id])?.status.success();
        Ok(json!({"fingerprint":id,"installed":installed,"supported":true}))
    }
    #[cfg(not(windows))]
    Ok(json!({"fingerprint":id,"supported":false}))
}
fn main() {
    tauri::Builder::default()
        .setup(|app| {
            use tauri::{
                menu::{Menu, MenuItem},
                tray::TrayIconBuilder,
            };
            let show = MenuItem::with_id(app, "show", "打开 AKV Studio", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "退出并停止服务", true, None::<&str>)?;
            let start = MenuItem::with_id(app, "start", "启动服务", true, None::<&str>)?;
            let stop = MenuItem::with_id(app, "stop", "停止服务", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &start, &stop, &quit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("AKV Studio")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "start" | "stop" => {
                        let app = app.clone();
                        let start = event.id.as_ref() == "start";
                        tauri::async_runtime::spawn(async move {
                            let result = service(app.state::<App>(), Some(start)).await;
                            if let Some(w) = app.get_webview_window("main") {
                                if result.is_err() {
                                    let _ = w.show();
                                }
                                let _ = w.eval("window.dispatchEvent(new Event('akv-status'))");
                            }
                        });
                    }
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .manage(App {
            vault: Vault::open(&directory().expect("user data directory")).expect("open database"),
            port: port().expect("AKV_PORT"),
            server: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            service,
            list,
            reveal,
            save,
            recycle,
            purge,
            keys,
            certificates,
            minimize,
            trust
        ])
        .run(tauri::generate_context!())
        .expect("AKV Studio");
}
