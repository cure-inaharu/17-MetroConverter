use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use tauri::AppHandle;
use url::Url;

use crate::models::{MediaInfo, MediaMetadata, MediaStreamSummary};
use crate::tools::{bundled_deno_path, capture_process, resolve_binary, ToolCache, ToolName};

#[derive(Deserialize)]
struct FfprobeDisposition {
    attached_pic: Option<i32>,
}

#[derive(Deserialize)]
struct FfprobeStream {
    index: Option<u32>,
    codec_type: Option<String>,
    codec_name: Option<String>,
    disposition: Option<FfprobeDisposition>,
    width: Option<Value>,
    height: Option<Value>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    sample_rate: Option<Value>,
    channels: Option<Value>,
    bit_rate: Option<Value>,
}

#[derive(Deserialize)]
struct FfprobeFormat {
    format_name: Option<String>,
    duration: Option<Value>,
    tags: Option<HashMap<String, Value>>,
}

#[derive(Deserialize)]
struct FfprobeResult {
    format: Option<FfprobeFormat>,
    streams: Option<Vec<FfprobeStream>>,
}

#[derive(Deserialize, Clone)]
struct YtDlpFormat {
    vcodec: Option<String>,
    acodec: Option<String>,
    width: Option<Value>,
    height: Option<Value>,
    fps: Option<Value>,
    asr: Option<Value>,
    audio_channels: Option<Value>,
    abr: Option<Value>,
    tbr: Option<Value>,
    filesize: Option<Value>,
    filesize_approx: Option<Value>,
}

#[derive(Deserialize)]
struct YtDlpResult {
    title: Option<String>,
    id: Option<String>,
    extractor: Option<String>,
    extractor_key: Option<String>,
    duration: Option<Value>,
    uploader: Option<String>,
    channel: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    upload_date: Option<String>,
    description: Option<String>,
    thumbnail: Option<String>,
    thumbnails: Option<Vec<Value>>,
    formats: Option<Vec<YtDlpFormat>>,
}

fn parse_f64(value: Option<&Value>) -> Option<f64> {
    let val = value?;
    match val {
        Value::Number(num) => num.as_f64().filter(|n| n.is_finite()),
        Value::String(text) => text.trim().parse::<f64>().ok().filter(|n| n.is_finite()),
        _ => None,
    }
}

fn parse_u32(value: Option<&Value>) -> Option<u32> {
    let n = parse_f64(value)?;
    if n > 0.0 && n <= u32::MAX as f64 {
        Some(n.round() as u32)
    } else {
        None
    }
}

fn parse_u64(value: Option<&Value>) -> Option<u64> {
    let n = parse_f64(value)?;
    if n > 0.0 && n <= u64::MAX as f64 {
        Some(n.round() as u64)
    } else {
        None
    }
}

fn parse_frame_rate(raw: Option<&str>) -> Option<f64> {
    let text = raw?;
    let mut parts = text.split('/');
    let num: f64 = parts.next()?.parse().ok()?;
    let den: f64 = parts.next()?.parse().ok()?;
    if !num.is_finite() || !den.is_finite() || den == 0.0 || num <= 0.0 {
        return None;
    }
    Some(num / den)
}

fn read_tag(tags: Option<&HashMap<String, Value>>, keys: &[&str]) -> String {
    let Some(map) = tags else {
        return String::new();
    };
    let mut normalized = HashMap::new();
    for (k, v) in map {
        let text = match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        };
        normalized.insert(k.to_lowercase(), text);
    }

    for key in keys {
        if let Some(val) = normalized.get(&key.to_lowercase()) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

fn stream_summary(stream: &FfprobeStream) -> MediaStreamSummary {
    let frame_rate = parse_frame_rate(stream.avg_frame_rate.as_deref())
        .or_else(|| parse_frame_rate(stream.r_frame_rate.as_deref()));

    MediaStreamSummary {
        codec: stream
            .codec_name
            .clone()
            .unwrap_or_else(|| "unknown".to_string()),
        width: parse_u32(stream.width.as_ref()),
        height: parse_u32(stream.height.as_ref()),
        frame_rate,
        sample_rate: parse_u32(stream.sample_rate.as_ref()),
        channels: parse_u32(stream.channels.as_ref()),
        bit_rate: parse_u64(stream.bit_rate.as_ref()),
    }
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

pub async fn probe_media_file(
    app: &AppHandle,
    cache: &ToolCache,
    file_path: &str,
) -> Result<MediaInfo, String> {
    if file_path.trim().is_empty() {
        return Err("ファイルパスが正しくありません。".to_string());
    }
    let path = PathBuf::from(file_path);
    let canonical = normalize_display_path(
        tokio::fs::canonicalize(&path)
            .await
            .unwrap_or_else(|_| path.clone()),
    );
    let meta = tokio::fs::metadata(&canonical)
        .await
        .map_err(|_| "選択したファイルが見つからないか、通常のファイルではありません。".to_string())?;
    if !meta.is_file() {
        return Err("選択したファイルが見つからないか、通常のファイルではありません。".to_string());
    }

    let ffprobe = resolve_binary(app, cache, ToolName::Ffprobe).await?;
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-show_format".to_string(),
        "-show_streams".to_string(),
        "-of".to_string(),
        "json".to_string(),
        canonical.to_string_lossy().into_owned(),
    ];

    let (stdout, _) = capture_process(&ffprobe, &args, 8 * 1024 * 1024, Duration::from_secs(30)).await?;
    let parsed: FfprobeResult = serde_json::from_str(&stdout)
        .map_err(|_| "FFprobeからメディア情報を読み取れませんでした。".to_string())?;

    let streams = parsed.streams.unwrap_or_default();
    let video = streams.iter().find(|s| {
        s.codec_type.as_deref() == Some("video")
            && s.disposition.as_ref().and_then(|d| d.attached_pic) != Some(1)
    });
    let audio = streams
        .iter()
        .find(|s| s.codec_type.as_deref() == Some("audio"));
    let artwork_stream_index = streams
        .iter()
        .find(|s| {
            s.codec_type.as_deref() == Some("video")
                && s.disposition.as_ref().and_then(|d| d.attached_pic) == Some(1)
        })
        .and_then(|s| s.index);

    let tags_map = parsed.format.as_ref().and_then(|f| f.tags.as_ref());
    let duration_seconds = parsed
        .format
        .as_ref()
        .and_then(|f| parse_f64(f.duration.as_ref()));
    let date = read_tag(tags_map, &["date", "year"]);
    let year: String = date.chars().take(4).collect();

    let fallback_ext = canonical
        .extension()
        .map(|e| e.to_string_lossy().to_uppercase())
        .unwrap_or_else(|| "MEDIA".to_string());
    let format_name = parsed
        .format
        .as_ref()
        .and_then(|f| f.format_name.clone())
        .unwrap_or(fallback_ext);
    let file_name = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "media".to_string());

    Ok(MediaInfo {
        file_path: Some(canonical.to_string_lossy().into_owned()),
        file_name,
        file_size: meta.len(),
        duration_seconds,
        format_name,
        tags: MediaMetadata {
            title: read_tag(tags_map, &["title"]),
            artist: read_tag(tags_map, &["artist", "album_artist"]),
            album: read_tag(tags_map, &["album"]),
            year,
            comment: read_tag(tags_map, &["comment", "description"]),
            track: read_tag(tags_map, &["track", "tracknumber"]),
        },
        video: video.map(stream_summary),
        audio: audio.map(stream_summary),
        has_artwork: artwork_stream_index.is_some(),
        artwork_stream_index,
    })
}

pub fn validated_media_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 {
        return Err("URLを入力してください。".to_string());
    }
    let parsed = Url::parse(trimmed).map_err(|_| "URLの形式が正しくありません。".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("http または https のURLを入力してください。".to_string());
    }
    Ok(parsed.to_string())
}

pub async fn probe_media_url(
    app: &AppHandle,
    cache: &ToolCache,
    raw_url: &str,
) -> Result<MediaInfo, String> {
    let url = validated_media_url(raw_url)?;
    let yt_dlp = resolve_binary(app, cache, ToolName::YtDlp).await?;
    let deno_path = bundled_deno_path(app).await;

    let mut args = vec![
        "--ignore-config".to_string(),
        "--dump-single-json".to_string(),
        "--skip-download".to_string(),
        "--no-warnings".to_string(),
    ];
    if let Some(deno) = deno_path {
        args.push("--js-runtimes".to_string());
        args.push(format!("deno:{}", deno.to_string_lossy()));
    }
    args.push("--no-playlist".to_string());
    args.push("--".to_string());
    args.push(url);

    let (stdout, _) = capture_process(&yt_dlp, &args, 32 * 1024 * 1024, Duration::from_secs(60)).await?;
    let parsed: YtDlpResult = serde_json::from_str(&stdout)
        .map_err(|_| "yt-dlpから動画・音声情報を読み取れませんでした。".to_string())?;

    let formats = parsed.formats.unwrap_or_default();
    let mut video_formats: Vec<YtDlpFormat> = formats
        .iter()
        .filter(|f| matches!(f.vcodec.as_deref(), Some(v) if v != "none"))
        .cloned()
        .collect();
    let mut audio_formats: Vec<YtDlpFormat> = formats
        .iter()
        .filter(|f| matches!(f.acodec.as_deref(), Some(a) if a != "none"))
        .cloned()
        .collect();

    video_formats.sort_by(|left, right| {
        let lh = parse_u32(left.height.as_ref()).unwrap_or(0);
        let rh = parse_u32(right.height.as_ref()).unwrap_or(0);
        let ltbr = parse_f64(left.tbr.as_ref()).unwrap_or(0.0);
        let rtbr = parse_f64(right.tbr.as_ref()).unwrap_or(0.0);
        rh.cmp(&lh)
            .then_with(|| rtbr.partial_cmp(&ltbr).unwrap_or(std::cmp::Ordering::Equal))
    });

    audio_formats.sort_by(|left, right| {
        let labr = parse_f64(left.abr.as_ref())
            .or_else(|| parse_f64(left.tbr.as_ref()))
            .unwrap_or(0.0);
        let rabr = parse_f64(right.abr.as_ref())
            .or_else(|| parse_f64(right.tbr.as_ref()))
            .unwrap_or(0.0);
        rabr.partial_cmp(&labr).unwrap_or(std::cmp::Ordering::Equal)
    });

    let best_video = video_formats.first();
    let best_audio = audio_formats.first();
    if best_video.is_none() && best_audio.is_none() {
        return Err("このURLからダウンロード可能な音声・動画を見つけられませんでした。".to_string());
    }

    let title = parsed
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or(parsed.id)
        .unwrap_or_else(|| "ダウンロードメディア".to_string());

    let video_size = best_video
        .and_then(|v| parse_u64(v.filesize.as_ref()).or_else(|| parse_u64(v.filesize_approx.as_ref())))
        .unwrap_or(0);
    let audio_size = best_audio
        .and_then(|a| parse_u64(a.filesize.as_ref()).or_else(|| parse_u64(a.filesize_approx.as_ref())))
        .unwrap_or(0);
    let video_has_audio = best_video
        .and_then(|v| v.acodec.as_deref())
        .map(|a| a != "none")
        .unwrap_or(false);
    let total_size = video_size + if video_has_audio { 0 } else { audio_size };

    let year: String = parsed
        .upload_date
        .unwrap_or_default()
        .chars()
        .take(4)
        .collect();

    let format_name = parsed
        .extractor_key
        .or(parsed.extractor)
        .unwrap_or_else(|| "WEB".to_string())
        .to_uppercase();

    let artist = parsed
        .artist
        .or(parsed.uploader)
        .or(parsed.channel)
        .unwrap_or_default();

    let video_summary = best_video.map(|v| MediaStreamSummary {
        codec: v.vcodec.clone().unwrap_or_else(|| "unknown".to_string()),
        width: parse_u32(v.width.as_ref()),
        height: parse_u32(v.height.as_ref()),
        frame_rate: parse_f64(v.fps.as_ref()),
        sample_rate: None,
        channels: None,
        bit_rate: parse_f64(v.tbr.as_ref()).map(|kbps| (kbps * 1000.0).round() as u64),
    });

    let audio_summary = best_audio.map(|a| MediaStreamSummary {
        codec: a.acodec.clone().unwrap_or_else(|| "unknown".to_string()),
        width: None,
        height: None,
        frame_rate: None,
        sample_rate: parse_u32(a.asr.as_ref()),
        channels: parse_u32(a.audio_channels.as_ref()),
        bit_rate: parse_f64(a.abr.as_ref())
            .or_else(|| parse_f64(a.tbr.as_ref()))
            .map(|kbps| (kbps * 1000.0).round() as u64),
    });

    let has_artwork = parsed
        .thumbnail
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty())
        || parsed
            .thumbnails
            .as_ref()
            .is_some_and(|list| !list.is_empty());

    Ok(MediaInfo {
        file_path: None,
        file_name: title.clone(),
        file_size: total_size,
        duration_seconds: parse_f64(parsed.duration.as_ref()),
        format_name,
        tags: MediaMetadata {
            title,
            artist,
            album: parsed.album.unwrap_or_default(),
            year,
            comment: parsed.description.unwrap_or_default(),
            track: String::new(),
        },
        video: video_summary,
        audio: audio_summary,
        has_artwork,
        artwork_stream_index: None,
    })
}
