mod convert;
mod models;
mod probe;
mod tools;

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use crate::convert::{run_conversion, TaskRegistry};
use crate::models::{
    ConversionOutcome, ConversionRequest, MediaInfo, MediaToolStatus, YtDlpUpdateResult,
};
use crate::probe::{probe_media_file, probe_media_url as probe_url, ProbeCache};
use crate::tools::{get_media_tool_status, perform_yt_dlp_update, ToolCache};

#[derive(Default)]
pub struct AppState {
    pub tool_cache: ToolCache,
    pub probe_cache: ProbeCache,
    pub tasks: TaskRegistry,
}

#[tauri::command]
async fn select_media_file() -> Result<Option<String>, String> {
    let picked = rfd::AsyncFileDialog::new()
        .set_title("変換するメディアを選択")
        .add_filter(
            "動画・音声ファイル",
            &[
                "mp4", "mkv", "webm", "mov", "avi", "m4v", "mp3", "m4a", "aac", "flac", "wav",
                "ogg", "opus", "wma",
            ],
        )
        .add_filter("すべてのファイル", &["*"])
        .pick_file()
        .await;

    Ok(picked.map(|handle| handle.path().to_string_lossy().into_owned()))
}

#[tauri::command]
async fn select_output_directory(current_directory: Option<String>) -> Result<Option<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title("保存先フォルダーを選択");
    let initial = current_directory
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(dirs::download_dir);

    if let Some(dir) = initial {
        dialog = dialog.set_directory(dir);
    }

    let picked = dialog.pick_folder().await;
    Ok(picked.map(|handle| handle.path().to_string_lossy().into_owned()))
}

#[tauri::command]
fn get_default_output_directory() -> String {
    dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .to_string_lossy()
        .into_owned()
}

#[tauri::command]
async fn get_tool_status(app: AppHandle, state: State<'_, AppState>) -> Result<MediaToolStatus, String> {
    Ok(get_media_tool_status(&app, &state.tool_cache).await)
}

#[tauri::command]
async fn update_yt_dlp(app: AppHandle, state: State<'_, AppState>) -> Result<YtDlpUpdateResult, String> {
    perform_yt_dlp_update(&app, &state.tool_cache).await
}

#[tauri::command]
async fn probe_media(
    app: AppHandle,
    state: State<'_, AppState>,
    file_path: String,
) -> Result<MediaInfo, String> {
    probe_media_file(&app, &state.tool_cache, &file_path).await
}

#[tauri::command]
async fn probe_media_url(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<MediaInfo, String> {
    probe_url(&app, &state.tool_cache, &state.probe_cache, &url).await
}

#[tauri::command]
async fn convert_media(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ConversionRequest,
) -> Result<ConversionOutcome, String> {
    run_conversion(&app, &state.tool_cache, &state.tasks, request).await
}

#[tauri::command]
async fn cancel_conversion(state: State<'_, AppState>, task_id: String) -> Result<bool, String> {
    if task_id.trim().is_empty() {
        return Ok(false);
    }
    Ok(state.tasks.cancel(&task_id).await)
}

#[tauri::command]
fn open_path(file_path: String) -> Result<(), String> {
    if file_path.trim().is_empty() {
        return Err("パスが正しくありません。".to_string());
    }
    let resolved = std::fs::canonicalize(&file_path).unwrap_or_else(|_| PathBuf::from(&file_path));
    #[cfg(target_os = "windows")]
    let resolved = {
        let raw = resolved.to_string_lossy();
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            if !stripped.starts_with("UNC\\") {
                PathBuf::from(stripped)
            } else {
                resolved
            }
        } else {
            resolved
        }
    };
    open::that(&resolved).map_err(|e| format!("パスを開けませんでした: {e}"))
}

#[tauri::command]
fn reveal_in_folder(file_path: String) -> Result<(), String> {
    if file_path.trim().is_empty() {
        return Err("ファイルパスが正しくありません。".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        // Avoid `\\?\` extended path prefix from canonicalize() since explorer.exe /select dislikes it.
        let clean = file_path.replace('/', "\\");
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{clean}"))
            .spawn()
            .map_err(|e| format!("フォルダーを開けませんでした: {e}"))?;
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        let path = PathBuf::from(&file_path);
        std::process::Command::new("open")
            .arg("-R")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Finderを開けませんでした: {e}"))?;
        return Ok(());
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let path = PathBuf::from(&file_path);
        let dir = path.parent().unwrap_or(&path);
        open::that(dir).map_err(|e| format!("フォルダーを開けませんでした: {e}"))
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .setup(|app| {
            if let Some(icon) = app.default_window_icon().cloned() {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.set_icon(icon);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            select_media_file,
            select_output_directory,
            get_default_output_directory,
            get_tool_status,
            update_yt_dlp,
            probe_media,
            probe_media_url,
            convert_media,
            cancel_conversion,
            open_path,
            reveal_in_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
