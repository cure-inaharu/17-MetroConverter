use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tauri::{AppHandle, Emitter};
use tempfile::TempDir;
use tokio::io::AsyncReadExt;
use tokio::sync::{watch, Mutex};
use url::Url;

use crate::models::{
    ConversionOutcome, ConversionProgress, ConversionRequest, ConversionSettings, MediaInfo,
    MediaSource,
};
use crate::probe::{probe_media_file, validated_media_url};
use crate::tools::{bundled_deno_path, configure_command, resolve_binary, ToolCache, ToolName};

#[derive(Default)]
pub struct TaskRegistry {
    inner: Mutex<TaskRegistryInner>,
}

#[derive(Default)]
struct TaskRegistryInner {
    senders: HashMap<String, watch::Sender<bool>>,
    cancelled: HashSet<String>,
}

impl TaskRegistry {
    pub async fn register(&self, task_id: &str) -> watch::Receiver<bool> {
        let mut guard = self.inner.lock().await;
        guard.cancelled.remove(task_id);
        let (tx, rx) = watch::channel(false);
        guard.senders.insert(task_id.to_string(), tx);
        rx
    }

    pub async fn cancel(&self, task_id: &str) -> bool {
        let mut guard = self.inner.lock().await;
        guard.cancelled.insert(task_id.to_string());
        if let Some(tx) = guard.senders.get(task_id) {
            let _ = tx.send(true);
        }
        true
    }

    pub async fn is_cancelled(&self, task_id: &str) -> bool {
        self.inner.lock().await.cancelled.contains(task_id)
    }

    pub async fn unregister(&self, task_id: &str) {
        let mut guard = self.inner.lock().await;
        guard.senders.remove(task_id);
        guard.cancelled.remove(task_id);
    }
}

fn is_one_of(value: &str, choices: &[&str]) -> bool {
    choices.contains(&value)
}

pub fn validate_conversion_request(req: &mut ConversionRequest) -> Result<(), String> {
    if req.task_id.is_empty() || req.task_id.len() > 100 || req.output_directory.trim().is_empty() {
        return Err("入力ファイルまたは出力先が正しくありません。".to_string());
    }

    match &mut req.source {
        MediaSource::File { path } => {
            if path.trim().is_empty() {
                return Err("入力ファイルが正しくありません。".to_string());
            }
        }
        MediaSource::Url { url } => {
            *url = validated_media_url(url)?;
        }
    }

    let s = &req.settings;
    let valid = is_one_of(&s.mode, &["video", "audio"])
        && is_one_of(&s.resolution, &["source", "2160", "1080", "720", "480", "360"])
        && is_one_of(&s.video_codec, &["h264", "hevc", "av1"])
        && is_one_of(&s.container, &["mp4", "mkv", "webm", "mov"])
        && is_one_of(&s.frame_rate, &["source", "60", "30", "24"])
        && is_one_of(&s.audio_format, &["mp3", "m4a", "flac", "wav", "opus"])
        && is_one_of(&s.bitrate, &["source", "320", "256", "192", "128"])
        && is_one_of(
            &s.sample_rate,
            &["source", "48000", "44100", "32000", "22050", "96000"],
        )
        && is_one_of(&s.channels, &["source", "2", "1"]);

    if !valid {
        return Err("変換設定に未対応の値があります。".to_string());
    }
    Ok(())
}

fn is_windows_reserved(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn safe_file_name(value: &str) -> String {
    let replaced: String = value
        .trim()
        .chars()
        .filter(|&c| (c as u32) >= 32 && (c as u32) != 127)
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            other => other,
        })
        .collect();

    let trimmed = replaced.trim_end_matches(['.', ' ']);
    let mut name: String = trimmed.chars().take(120).collect();
    if name.is_empty() || name == "." || name == ".." {
        name = "metro_media".to_string();
    }
    if is_windows_reserved(&name) {
        name = format!("_{name}");
    }
    name
}

fn output_extension(settings: &ConversionSettings) -> String {
    if settings.mode == "audio" {
        match settings.audio_format.as_str() {
            "mp3" => ".mp3".to_string(),
            "m4a" => ".m4a".to_string(),
            "flac" => ".flac".to_string(),
            "wav" => ".wav".to_string(),
            "opus" => ".opus".to_string(),
            _ => format!(".{}", settings.audio_format),
        }
    } else {
        format!(".{}", settings.container)
    }
}

fn sanitize_metadata_value(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|&c| (c as u32) >= 32 && (c as u32) != 127)
        .collect();
    cleaned.trim().chars().take(500).collect()
}

fn metadata_args(req: &ConversionRequest) -> Vec<String> {
    let entries = [
        (req.include_metadata.title, &req.metadata.title, "title"),
        (req.include_metadata.artist, &req.metadata.artist, "artist"),
        (req.include_metadata.album, &req.metadata.album, "album"),
        (req.include_metadata.year, &req.metadata.year, "date"),
        (
            req.include_metadata.comment,
            &req.metadata.comment,
            "comment",
        ),
        (req.include_metadata.track, &req.metadata.track, "track"),
    ];

    let mut args = Vec::new();
    for (enabled, raw, key) in entries {
        if !enabled {
            continue;
        }
        let val = sanitize_metadata_value(raw);
        if !val.is_empty() {
            args.push("-metadata".to_string());
            args.push(format!("{key}={val}"));
        }
    }
    args
}

fn video_dimensions(info: &MediaInfo, resolution: &str) -> Option<(u32, u32)> {
    if resolution == "source" {
        return None;
    }
    let video = info.video.as_ref()?;
    let src_w = video.width?;
    let src_h = video.height?;
    if src_w == 0 || src_h == 0 {
        return None;
    }
    let requested_h: u32 = resolution.parse().ok()?;
    let target_h = requested_h.min(src_h);
    let ratio = target_h as f64 / src_h as f64;
    let width = (2u32).max(((src_w as f64 * ratio) / 2.0).round() as u32 * 2);
    let height = (2u32).max((target_h / 2) * 2);
    Some((width, height))
}

enum ArtworkInput<'a> {
    ExternalFile(&'a Path),
    InputStream(u32),
}

fn supports_artwork(settings: &ConversionSettings) -> bool {
    if settings.mode == "audio" {
        matches!(settings.audio_format.as_str(), "mp3" | "m4a" | "flac")
    } else {
        matches!(settings.container.as_str(), "mp4" | "mkv" | "mov")
    }
}

fn ffmpeg_arguments(
    req: &ConversionRequest,
    info: &MediaInfo,
    input_path: &Path,
    artwork_path: Option<&Path>,
    output_path: &Path,
) -> Result<Vec<String>, String> {
    let s = &req.settings;
    let artwork = if req.include_metadata.artwork && supports_artwork(s) {
        if let Some(path) = artwork_path {
            Some(ArtworkInput::ExternalFile(path))
        } else {
            info.artwork_stream_index.map(ArtworkInput::InputStream)
        }
    } else {
        None
    };

    let mut args = vec![
        "-hide_banner".to_string(),
        "-nostdin".to_string(),
        "-n".to_string(),
        "-i".to_string(),
        input_path.to_string_lossy().into_owned(),
    ];

    if let Some(ArtworkInput::ExternalFile(art_path)) = artwork {
        args.push("-i".to_string());
        args.push(art_path.to_string_lossy().into_owned());
    }

    if s.mode == "video" {
        if info.video.is_none() {
            return Err("動画ストリームがないため、動画変換できません。".to_string());
        }
        if s.container == "webm" && s.video_codec != "av1" {
            return Err("WebMではAV1を選択してください。".to_string());
        }
        if s.container == "mov" && s.video_codec == "av1" {
            return Err(
                "MOVではAV1を選択できません。MP4、MKV、またはWebMを選んでください。".to_string(),
            );
        }

        args.extend(["-map".to_string(), "0:v:0".to_string(), "-map".to_string(), "0:a?".to_string()]);
        match artwork {
            Some(ArtworkInput::ExternalFile(_)) => {
                args.extend(["-map".to_string(), "1:v:0".to_string()]);
            }
            Some(ArtworkInput::InputStream(idx)) => {
                args.extend(["-map".to_string(), format!("0:{idx}")]);
            }
            None => {}
        }

        args.extend([
            "-sn".to_string(),
            "-dn".to_string(),
            "-map_metadata".to_string(),
            "-1".to_string(),
        ]);

        if let Some((w, h)) = video_dimensions(info, &s.resolution) {
            args.push("-filter:v:0".to_string());
            args.push(format!("scale={w}:{h}"));
        }

        let encoder = match s.video_codec.as_str() {
            "h264" => "libx264",
            "hevc" => "libx265",
            "av1" => "libaom-av1",
            _ => return Err("未対応の映像コーデックです。".to_string()),
        };

        args.extend([
            "-c:v:0".to_string(),
            encoder.to_string(),
            "-pix_fmt:v:0".to_string(),
            "yuv420p".to_string(),
        ]);

        match s.video_codec.as_str() {
            "h264" => args.extend([
                "-preset".into(),
                "medium".into(),
                "-crf".into(),
                "20".into(),
            ]),
            "hevc" => args.extend([
                "-preset".into(),
                "medium".into(),
                "26".into(),
            ]),
            "av1" => args.extend([
                "-cpu-used".into(),
                "6".into(),
                "-crf".into(),
                "32".into(),
                "-b:v:0".into(),
                "0".into(),
            ]),
            _ => {}
        }

        if s.frame_rate != "source" {
            args.push("-r:v:0".to_string());
            args.push(s.frame_rate.clone());
        }

        if artwork.is_some() {
            args.extend([
                "-c:v:1".into(),
                "copy".into(),
                "-disposition:v:1".into(),
                "attached_pic".into(),
            ]);
        }

        if s.container == "webm" {
            args.extend(["-c:a".into(), "libopus".into()]);
        } else if s.container == "mkv" {
            args.extend(["-c:a".into(), "copy".into()]);
        } else {
            args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]);
        }

        if s.container == "mp4" {
            args.extend(["-movflags".into(), "+faststart".into()]);
        }
    } else {
        if info.audio.is_none() {
            return Err("音声ストリームがないため、音声変換できません。".to_string());
        }
        let encoder = match s.audio_format.as_str() {
            "mp3" => "libmp3lame",
            "m4a" => "aac",
            "flac" => "flac",
            "wav" => "pcm_s16le",
            "opus" => "libopus",
            _ => return Err("未対応の音声形式です。".to_string()),
        };

        args.extend(["-map".into(), "0:a:0".into()]);
        match artwork {
            Some(ArtworkInput::ExternalFile(_)) => {
                args.extend(["-map".into(), "1:v:0".into()]);
            }
            Some(ArtworkInput::InputStream(idx)) => {
                args.extend(["-map".into(), format!("0:{idx}")]);
            }
            None => {
                args.push("-vn".into());
            }
        }

        args.extend([
            "-map_metadata".into(),
            "-1".into(),
            "-c:a".into(),
            encoder.into(),
        ]);

        if artwork.is_some() {
            args.extend([
                "-c:v:0".into(),
                "copy".into(),
                "-disposition:v:0".into(),
                "attached_pic".into(),
            ]);
            if s.audio_format == "mp3" {
                args.extend(["-id3v2_version".into(), "3".into()]);
            }
        }

        if s.audio_format != "flac" && s.audio_format != "wav" {
            if s.bitrate != "source" {
                args.push("-b:a".to_string());
                args.push(format!("{}k", s.bitrate));
            } else if let Some(bit_rate) = info.audio.as_ref().and_then(|a| a.bit_rate) {
                let kbps = (8u64).max((bit_rate as f64 / 1000.0).round() as u64);
                args.push("-b:a".to_string());
                args.push(format!("{kbps}k"));
            }
        }

        if s.sample_rate != "source" {
            args.push("-ar".to_string());
            args.push(s.sample_rate.clone());
        }
        if s.channels != "source" {
            args.push("-ac".to_string());
            args.push(s.channels.clone());
        }
    }

    args.extend(metadata_args(req));
    args.extend([
        "-progress".into(),
        "pipe:1".into(),
        "-stats_period".into(),
        "0.5".into(),
        "-nostats".into(),
        output_path.to_string_lossy().into_owned(),
    ]);

    Ok(args)
}

fn parse_timestamp(value: &str) -> Option<f64> {
    let mut parts = value.trim().split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

fn normalize_display_path(path: PathBuf) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let raw = path.to_string_lossy();
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            if !stripped.starts_with("UNC\\") {
                return PathBuf::from(stripped);
            }
        }
    }
    path
}

async fn create_output_path(req: &ConversionRequest, source_path: &Path) -> Result<PathBuf, String> {
    let input_meta = tokio::fs::metadata(source_path).await.map_err(|_| {
        "入力ファイルが見つかりません。再度ファイルを選択してください。".to_string()
    })?;
    if !input_meta.is_file() {
        return Err("入力ファイルが見つかりません。再度ファイルを選択してください。".to_string());
    }

    let output_dir = PathBuf::from(&req.output_directory);
    tokio::fs::create_dir_all(&output_dir)
        .await
        .map_err(|e| format!("保存先フォルダーを作成できませんでした: {e}"))?;

    let canonical_dir = normalize_display_path(
        tokio::fs::canonicalize(&output_dir)
            .await
            .unwrap_or(output_dir),
    );
    let canonical_in = normalize_display_path(
        tokio::fs::canonicalize(source_path)
            .await
            .unwrap_or_else(|_| source_path.to_path_buf()),
    );

    let filename = format!("{}{}", safe_file_name(&req.output_name), output_extension(&req.settings));
    let output_path = canonical_dir.join(filename);

    let same_path = if cfg!(target_os = "windows") {
        output_path
            .to_string_lossy()
            .eq_ignore_ascii_case(&canonical_in.to_string_lossy())
    } else {
        output_path == canonical_in
    };
    if same_path {
        return Err("出力ファイル名が入力ファイルと同じです。別の名前を指定してください。".to_string());
    }

    if tokio::fs::try_exists(&output_path).await.unwrap_or(false) {
        return Err(
            "同じ名前の出力ファイルが既にあります。ファイル名を変更してください。".to_string(),
        );
    }

    Ok(output_path)
}

fn emit_progress(app: &AppHandle, task_id: &str, progress: Option<u32>, stage: Option<&str>) {
    let payload = ConversionProgress {
        task_id: task_id.to_string(),
        progress,
        stage: stage.map(ToOwned::to_owned),
    };
    let _ = app.emit("media:progress", payload);
}

fn parse_percent_from_line(line: &str) -> Option<f64> {
    for token in line.split_whitespace() {
        if let Some(num_str) = token.strip_suffix('%') {
            if let Ok(pct) = num_str.parse::<f64>() {
                if pct.is_finite() && (0.0..=100.0).contains(&pct) {
                    return Some(pct);
                }
            }
        }
    }
    None
}

async fn download_url(
    app: &AppHandle,
    cache: &ToolCache,
    tasks: &TaskRegistry,
    req: &ConversionRequest,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<Option<(PathBuf, Option<PathBuf>, TempDir)>, String> {
    let source_url = match &req.source {
        MediaSource::Url { url } => url.clone(),
        _ => return Err("URL入力が正しくありません。".to_string()),
    };

    let (yt_dlp_res, ffmpeg_res, deno_path) = tokio::join!(
        resolve_binary(app, cache, ToolName::YtDlp),
        resolve_binary(app, cache, ToolName::Ffmpeg),
        bundled_deno_path(app, cache),
    );
    let yt_dlp = yt_dlp_res?;
    let ffmpeg = ffmpeg_res?;

    let temp_dir = tempfile::Builder::new()
        .prefix("metroconverter-")
        .tempdir()
        .map_err(|e| format!("一時フォルダーを作成できませんでした: {e}"))?;

    if tasks.is_cancelled(&req.task_id).await || *cancel_rx.borrow() {
        return Ok(None);
    }

    let resolution = req.settings.resolution.as_str();
    let video_format = if resolution == "source" {
        "bestvideo+bestaudio/best".to_string()
    } else {
        format!(
            "bestvideo[height<={resolution}]+bestaudio/best[height<={resolution}]/bestvideo+bestaudio/best"
        )
    };
    let format_selector = if req.settings.mode == "audio" {
        "bestaudio/best".to_string()
    } else {
        video_format
    };

    let output_template = temp_dir.path().join("media.%(ext)s");
    let thumb_template = temp_dir.path().join("thumb.%(ext)s");
    let fetch_artwork = req.include_metadata.artwork && supports_artwork(&req.settings);
    let mut args = vec![
        "--ignore-config".to_string(),
        "--no-warnings".to_string(),
        "--no-playlist".to_string(),
        "--newline".to_string(),
        "--progress".to_string(),
    ];

    if let Some(deno) = deno_path {
        args.push("--js-runtimes".to_string());
        args.push(format!("deno:{}", deno.to_string_lossy()));
    }

    let ffmpeg_str = ffmpeg.to_string_lossy();
    if ffmpeg_str != "ffmpeg" && ffmpeg_str != "ffmpeg.exe" {
        args.push("--ffmpeg-location".to_string());
        args.push(ffmpeg_str.into_owned());
    }

    if fetch_artwork {
        args.extend([
            "--write-thumbnail".to_string(),
            "--convert-thumbnails".to_string(),
            "jpg".to_string(),
            "-o".to_string(),
            format!("thumbnail:{}", thumb_template.to_string_lossy()),
        ]);
    }

    args.extend([
        "-f".to_string(),
        format_selector,
        "--merge-output-format".to_string(),
        "mkv".to_string(),
        "-o".to_string(),
        output_template.to_string_lossy().into_owned(),
        "--".to_string(),
        source_url.clone(),
    ]);

    let mut cmd = configure_command(&yt_dlp);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|_| "yt-dlpを起動できませんでした。".to_string())?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "yt-dlpの出力を取得できませんでした。".to_string())?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "yt-dlpのエラー出力を取得できませんでした。".to_string())?;

    let mut stdout_buf = [0u8; 4096];
    let mut stderr_buf = [0u8; 4096];
    let mut progress_buffer = String::new();
    let mut stderr_tail = String::new();
    let mut stdout_done = false;
    let mut stderr_done = false;

    loop {
        if stdout_done && stderr_done {
            break;
        }
        tokio::select! {
            _ = cancel_rx.changed() => {
                if *cancel_rx.borrow() {
                    let _ = child.kill().await;
                    return Ok(None);
                }
            }
            read_out = stdout_pipe.read(&mut stdout_buf), if !stdout_done => {
                match read_out {
                    Ok(0) | Err(_) => stdout_done = true,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&stdout_buf[..n]);
                        progress_buffer.push_str(&text);
                        while let Some(pos) = progress_buffer.find(['\n', '\r']) {
                            let line = progress_buffer[..pos].to_string();
                            progress_buffer.drain(..=pos);
                            if let Some(pct) = parse_percent_from_line(&line) {
                                let scaled = (pct * 0.34).floor().min(34.0) as u32;
                                emit_progress(app, &req.task_id, Some(scaled), Some("downloading"));
                            }
                        }
                    }
                }
            }
            read_err = stderr_pipe.read(&mut stderr_buf), if !stderr_done => {
                match read_err {
                    Ok(0) | Err(_) => stderr_done = true,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&stderr_buf[..n]);
                        stderr_tail.push_str(&text);
                        if stderr_tail.len() > 16000 {
                            let keep_from = stderr_tail
                                .char_indices()
                                .rev()
                                .take(12000)
                                .last()
                                .map(|(idx, _)| idx)
                                .unwrap_or(0);
                            stderr_tail.drain(..keep_from);
                        }
                        progress_buffer.push_str(&text);
                        while let Some(pos) = progress_buffer.find(['\n', '\r']) {
                            let line = progress_buffer[..pos].to_string();
                            progress_buffer.drain(..=pos);
                            if let Some(pct) = parse_percent_from_line(&line) {
                                let scaled = (pct * 0.34).floor().min(34.0) as u32;
                                emit_progress(app, &req.task_id, Some(scaled), Some("downloading"));
                            }
                        }
                    }
                }
            }
        }
    }

    let status = tokio::select! {
        _ = cancel_rx.changed() => {
            let _ = child.kill().await;
            return Ok(None);
        }
        res = child.wait() => res.map_err(|e| format!("yt-dlpの終了待機に失敗しました: {e}"))?,
    };

    if tasks.is_cancelled(&req.task_id).await || *cancel_rx.borrow() {
        return Ok(None);
    }

    if !status.success() {
        let output = stderr_tail.trim();
        if output.to_ascii_lowercase().contains("http error 403: forbidden") {
            let is_youtube = Url::parse(&source_url)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
                .map(|host| {
                    host == "youtube.com"
                        || host.ends_with(".youtube.com")
                        || host == "youtu.be"
                })
                .unwrap_or(false);

            return Err(if is_youtube {
                "YouTubeからメディアを取得できません（HTTP 403）。YouTube側の配信制限（PO Token）またはネットワーク/IP制限の可能性があります。yt-dlpを最新版に更新して再試行してください。".to_string()
            } else {
                "配信サイトからメディアを取得できません（HTTP 403）。サイト側のアクセス制限またはネットワーク/IP制限の可能性があります。".to_string()
            });
        }
        return Err(if output.is_empty() {
            "yt-dlpによるダウンロードに失敗しました。".to_string()
        } else {
            output.to_string()
        });
    }

    let mut entries = tokio::fs::read_dir(temp_dir.path())
        .await
        .map_err(|e| format!("ダウンロード結果の確認に失敗しました: {e}"))?;
    let mut outputs = Vec::new();
    let mut thumbnails = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".part") || name.ends_with(".ytdl") {
            continue;
        }
        if name.starts_with("thumb.") {
            thumbnails.push(path);
        } else {
            outputs.push(path);
        }
    }

    if outputs.len() != 1 {
        return Err("yt-dlpのダウンロード結果を特定できませんでした。".to_string());
    }

    let artwork_path = thumbnails
        .iter()
        .find(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg"))
        })
        .cloned()
        .or_else(|| thumbnails.into_iter().next());

    emit_progress(app, &req.task_id, Some(35), Some("converting"));
    Ok(Some((outputs.remove(0), artwork_path, temp_dir)))
}

pub async fn run_conversion(
    app: &AppHandle,
    cache: &ToolCache,
    tasks: &TaskRegistry,
    mut req: ConversionRequest,
) -> Result<ConversionOutcome, String> {
    validate_conversion_request(&mut req)?;
    let task_id = req.task_id.clone();
    let mut cancel_rx = tasks.register(&task_id).await;

    let result = async {
        let is_remote = matches!(req.source, MediaSource::Url { .. });
        let (input_path, artwork_path, _temp_guard) = match &req.source {
            MediaSource::File { path } => (PathBuf::from(path), None, None),
            MediaSource::Url { .. } => {
                match download_url(app, cache, tasks, &req, &mut cancel_rx).await? {
                    Some((downloaded_path, artwork_path, temp_dir)) => {
                        (downloaded_path, artwork_path, Some(temp_dir))
                    }
                    None => return Ok(ConversionOutcome::Cancelled),
                }
            }
        };

        if tasks.is_cancelled(&task_id).await || *cancel_rx.borrow() {
            return Ok(ConversionOutcome::Cancelled);
        }

        let info = probe_media_file(app, cache, &input_path.to_string_lossy()).await?;
        let output_path = create_output_path(&req, &input_path).await?;
        let ffmpeg = resolve_binary(app, cache, ToolName::Ffmpeg).await?;

        if tasks.is_cancelled(&task_id).await || *cancel_rx.borrow() {
            return Ok(ConversionOutcome::Cancelled);
        }

        let args = ffmpeg_arguments(
            &req,
            &info,
            &input_path,
            artwork_path.as_deref(),
            &output_path,
        )?;
        let duration = info.duration_seconds.unwrap_or(0.0);

        let mut cmd = configure_command(&ffmpeg);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|_| "FFmpegを起動できませんでした。".to_string())?;

        let mut stdout_pipe = child
            .stdout
            .take()
            .ok_or_else(|| "FFmpegの進捗出力を取得できませんでした。".to_string())?;
        let mut stderr_pipe = child
            .stderr
            .take()
            .ok_or_else(|| "FFmpegのエラー出力を取得できませんでした。".to_string())?;

        let mut stdout_buf = [0u8; 4096];
        let mut stderr_buf = [0u8; 4096];
        let mut progress_buffer = String::new();
        let mut stderr_tail = String::new();
        let mut stdout_done = false;
        let mut stderr_done = false;

        loop {
            if stdout_done && stderr_done {
                break;
            }
            tokio::select! {
                _ = cancel_rx.changed() => {
                    if *cancel_rx.borrow() {
                        let _ = child.kill().await;
                        let _ = tokio::fs::remove_file(&output_path).await;
                        emit_progress(app, &task_id, None, None);
                        return Ok(ConversionOutcome::Cancelled);
                    }
                }
                read_out = stdout_pipe.read(&mut stdout_buf), if !stdout_done => {
                    match read_out {
                        Ok(0) | Err(_) => stdout_done = true,
                        Ok(n) => {
                            progress_buffer.push_str(&String::from_utf8_lossy(&stdout_buf[..n]));
                            let mut out_seconds: Option<f64> = None;
                            while let Some(pos) = progress_buffer.find('\n') {
                                let line = progress_buffer[..pos].trim().to_string();
                                progress_buffer.drain(..=pos);
                                if let Some((key, value)) = line.split_once('=') {
                                    if key == "out_time_us" || key == "out_time_ms" {
                                        if let Ok(us) = value.parse::<f64>() {
                                            if us.is_finite() && us >= 0.0 {
                                                out_seconds = Some(us / 1_000_000.0);
                                            }
                                        }
                                    } else if key == "out_time" {
                                        if let Some(ts) = parse_timestamp(value) {
                                            out_seconds = Some(ts);
                                        }
                                    } else if key == "progress" && value == "end" {
                                        emit_progress(app, &task_id, Some(100), Some("converting"));
                                    }
                                }
                            }
                            if let Some(secs) = out_seconds {
                                if duration > 0.0 {
                                    let ratio = (secs / duration).min(0.99).max(0.0);
                                    let pct = if is_remote {
                                        35 + (ratio * 65.0).floor() as u32
                                    } else {
                                        (ratio * 100.0).floor() as u32
                                    };
                                    emit_progress(app, &task_id, Some(pct), Some("converting"));
                                }
                            }
                        }
                    }
                }
                read_err = stderr_pipe.read(&mut stderr_buf), if !stderr_done => {
                    match read_err {
                        Ok(0) | Err(_) => stderr_done = true,
                        Ok(n) => {
                            stderr_tail.push_str(&String::from_utf8_lossy(&stderr_buf[..n]));
                            if stderr_tail.len() > 16000 {
                                let keep_from = stderr_tail
                                    .char_indices()
                                    .rev()
                                    .take(12000)
                                    .last()
                                    .map(|(idx, _)| idx)
                                    .unwrap_or(0);
                                stderr_tail.drain(..keep_from);
                            }
                        }
                    }
                }
            }
        }

        let status = tokio::select! {
            _ = cancel_rx.changed() => {
                let _ = child.kill().await;
                let _ = tokio::fs::remove_file(&output_path).await;
                emit_progress(app, &task_id, None, None);
                return Ok(ConversionOutcome::Cancelled);
            }
            res = child.wait() => res.map_err(|e| format!("FFmpegの終了待機に失敗しました: {e}"))?,
        };

        if tasks.is_cancelled(&task_id).await || *cancel_rx.borrow() {
            let _ = tokio::fs::remove_file(&output_path).await;
            emit_progress(app, &task_id, None, None);
            return Ok(ConversionOutcome::Cancelled);
        }

        if !status.success() {
            let _ = tokio::fs::remove_file(&output_path).await;
            let msg = stderr_tail.trim();
            return Err(if msg.is_empty() {
                "FFmpegによる変換に失敗しました。".to_string()
            } else {
                msg.to_string()
            });
        }

        let out_meta = tokio::fs::metadata(&output_path)
            .await
            .map_err(|_| "出力ファイルを確認できませんでした。".to_string())?;
        if out_meta.len() == 0 {
            let _ = tokio::fs::remove_file(&output_path).await;
            return Err("出力ファイルが空です。".to_string());
        }

        emit_progress(app, &task_id, Some(100), Some("converting"));
        Ok(ConversionOutcome::Completed {
            output_path: output_path.to_string_lossy().into_owned(),
        })
    }
    .await;

    tasks.unregister(&task_id).await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{IncludeMetadata, MediaMetadata, MediaStreamSummary};

    #[test]
    fn sanitizes_filenames_and_reserved_names() {
        assert_eq!(safe_file_name("  hello:world?.mp4.. "), "hello_world_.mp4");
        assert_eq!(safe_file_name("CON"), "_CON");
        assert_eq!(safe_file_name("..."), "metro_media");
        assert_eq!(safe_file_name("日本語タイトル/テスト"), "日本語タイトル_テスト");
    }

    #[test]
    fn parses_timestamps_and_percent_lines() {
        assert_eq!(parse_timestamp("01:02:03.5"), Some(3723.5));
        assert_eq!(parse_timestamp("invalid"), None);
        assert_eq!(
            parse_percent_from_line("[download]  42.5% of   10.00MiB at 1.00MiB/s"),
            Some(42.5)
        );
    }

    #[test]
    fn builds_expected_ffmpeg_video_arguments() {
        let req = ConversionRequest {
            task_id: "t1".into(),
            source: MediaSource::File {
                path: "in.mp4".into(),
            },
            output_directory: "out".into(),
            output_name: "movie".into(),
            settings: ConversionSettings {
                mode: "video".into(),
                resolution: "720".into(),
                video_codec: "h264".into(),
                container: "mp4".into(),
                frame_rate: "30".into(),
                audio_format: "m4a".into(),
                bitrate: "256".into(),
                sample_rate: "44100".into(),
                channels: "source".into(),
            },
            metadata: MediaMetadata {
                title: "My Video".into(),
                artist: "Creator".into(),
                album: "".into(),
                year: "2026".into(),
                comment: "".into(),
                track: "".into(),
            },
            include_metadata: IncludeMetadata {
                title: true,
                artist: true,
                album: true,
                year: true,
                comment: true,
                track: false,
                artwork: true,
            },
        };
        let info = MediaInfo {
            file_path: Some("in.mp4".into()),
            file_name: "in.mp4".into(),
            file_size: 1000,
            duration_seconds: Some(10.0),
            format_name: "mp4".into(),
            tags: req.metadata.clone(),
            video: Some(MediaStreamSummary {
                codec: "h264".into(),
                width: Some(1920),
                height: Some(1080),
                frame_rate: Some(60.0),
                sample_rate: None,
                channels: None,
                bit_rate: None,
            }),
            audio: None,
            has_artwork: false,
            artwork_stream_index: None,
        };

        let args = ffmpeg_arguments(
            &req,
            &info,
            Path::new("in.mp4"),
            Some(Path::new("thumb.jpg")),
            Path::new("out.mp4"),
        )
        .expect("should build args");
        assert!(args.contains(&"scale=1280:720".to_string()));
        assert!(args.contains(&"libx264".to_string()));
        assert!(args.contains(&"title=My Video".to_string()));
        assert!(args.contains(&"+faststart".to_string()));
        assert!(args.contains(&"attached_pic".to_string()));
        assert!(args.contains(&"thumb.jpg".to_string()));
    }

    #[test]
    fn builds_expected_ffmpeg_audio_artwork_arguments() {
        let req = ConversionRequest {
            task_id: "t2".into(),
            source: MediaSource::Url {
                url: "https://soundcloud.com/artist/track".into(),
            },
            output_directory: "out".into(),
            output_name: "song".into(),
            settings: ConversionSettings {
                mode: "audio".into(),
                resolution: "source".into(),
                video_codec: "h264".into(),
                container: "mp4".into(),
                frame_rate: "source".into(),
                audio_format: "mp3".into(),
                bitrate: "320".into(),
                sample_rate: "44100".into(),
                channels: "source".into(),
            },
            metadata: MediaMetadata {
                title: "Song".into(),
                artist: "Artist".into(),
                album: "".into(),
                year: "".into(),
                comment: "".into(),
                track: "".into(),
            },
            include_metadata: IncludeMetadata {
                title: true,
                artist: true,
                album: false,
                year: false,
                comment: false,
                track: false,
                artwork: true,
            },
        };
        let info = MediaInfo {
            file_path: Some("in.m4a".into()),
            file_name: "in.m4a".into(),
            file_size: 1000,
            duration_seconds: Some(120.0),
            format_name: "m4a".into(),
            tags: req.metadata.clone(),
            video: None,
            audio: Some(MediaStreamSummary {
                codec: "aac".into(),
                width: None,
                height: None,
                frame_rate: None,
                sample_rate: Some(44100),
                channels: Some(2),
                bit_rate: Some(256000),
            }),
            has_artwork: false,
            artwork_stream_index: None,
        };

        let args = ffmpeg_arguments(
            &req,
            &info,
            Path::new("in.m4a"),
            Some(Path::new("thumb.jpg")),
            Path::new("out.mp3"),
        )
        .expect("should build audio args");
        assert!(!args.contains(&"-vn".to_string()));
        assert!(args.contains(&"-id3v2_version".to_string()));
        assert!(args.contains(&"attached_pic".to_string()));
        assert!(args.contains(&"thumb.jpg".to_string()));
    }
}
