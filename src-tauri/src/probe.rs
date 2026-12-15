use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::AppHandle;
use tokio::sync::RwLock;
use url::Url;

use crate::models::{MediaInfo, MediaMetadata, MediaStreamSummary};
use crate::tools::{bundled_deno_path, capture_process, resolve_binary, ToolCache, ToolName};

const PROBE_CACHE_TTL: Duration = Duration::from_secs(300);
const PROBE_CACHE_MAX_ENTRIES: usize = 32;

#[derive(Default)]
pub struct ProbeCache {
    entries: RwLock<HashMap<String, (Instant, MediaInfo)>>,
}

impl ProbeCache {
    pub async fn get(&self, url: &str) -> Option<MediaInfo> {
        let now = Instant::now();
        let guard = self.entries.read().await;
        guard.get(url).and_then(|(inserted_at, info)| {
            if now.duration_since(*inserted_at) <= PROBE_CACHE_TTL {
                Some(info.clone())
            } else {
                None
            }
        })
    }

    pub async fn insert(&self, url: String, info: MediaInfo) {
        let now = Instant::now();
        let mut guard = self.entries.write().await;
        guard.retain(|_, (inserted_at, _)| now.duration_since(*inserted_at) <= PROBE_CACHE_TTL);
        if guard.len() >= PROBE_CACHE_MAX_ENTRIES && !guard.contains_key(&url) {
            if let Some(oldest_key) = guard
                .iter()
                .min_by_key(|(_, (inserted_at, _))| *inserted_at)
                .map(|(k, _)| k.clone())
            {
                guard.remove(&oldest_key);
            }
        }
        guard.insert(url, (now, info));
    }
}

fn shared_http_client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .connect_timeout(Duration::from_secs(3))
                .build()
                .ok()
        })
        .as_ref()
}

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

#[derive(Deserialize)]
struct InnertubePlayabilityStatus {
    status: Option<String>,
}

#[derive(Deserialize)]
struct InnertubeThumbnails {
    thumbnails: Option<Vec<Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InnertubeVideoDetails {
    video_id: Option<String>,
    title: Option<String>,
    length_seconds: Option<Value>,
    author: Option<String>,
    short_description: Option<String>,
    thumbnail: Option<InnertubeThumbnails>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InnertubeMicroformatRenderer {
    publish_date: Option<String>,
    upload_date: Option<String>,
    owner_channel_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InnertubeMicroformat {
    player_microformat_renderer: Option<InnertubeMicroformatRenderer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InnertubeFormat {
    mime_type: Option<String>,
    width: Option<Value>,
    height: Option<Value>,
    fps: Option<Value>,
    bitrate: Option<Value>,
    average_bitrate: Option<Value>,
    content_length: Option<Value>,
    audio_sample_rate: Option<Value>,
    audio_channels: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InnertubeStreamingData {
    formats: Option<Vec<InnertubeFormat>>,
    adaptive_formats: Option<Vec<InnertubeFormat>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InnertubePlayerResponse {
    playability_status: Option<InnertubePlayabilityStatus>,
    video_details: Option<InnertubeVideoDetails>,
    microformat: Option<InnertubeMicroformat>,
    streaming_data: Option<InnertubeStreamingData>,
}

fn is_valid_youtube_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_youtube_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url) else {
        return false;
    };
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtu.be"
        || host == "www.youtu.be"
}

fn extract_youtube_video_id(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();

    if host == "youtu.be" || host == "www.youtu.be" {
        let candidate = parsed.path_segments()?.next()?;
        return is_valid_youtube_video_id(candidate).then(|| candidate.to_string());
    }

    if host == "youtube.com" || host.ends_with(".youtube.com") {
        let segments: Vec<&str> = parsed
            .path_segments()
            .map(|s| s.filter(|seg| !seg.is_empty()).collect())
            .unwrap_or_default();

        if segments.first().copied() == Some("watch") {
            for (k, v) in parsed.query_pairs() {
                if k == "v" && is_valid_youtube_video_id(&v) {
                    return Some(v.into_owned());
                }
            }
            return None;
        }

        if let Some(first) = segments.first().copied() {
            if matches!(first, "shorts" | "live" | "embed" | "v") {
                if let Some(candidate) = segments.get(1).copied() {
                    if is_valid_youtube_video_id(candidate) {
                        return Some(candidate.to_string());
                    }
                }
            }
        }
    }

    None
}

fn parse_mime_codecs(mime_type: &str) -> (Option<String>, Option<String>) {
    let lower = mime_type.to_ascii_lowercase();
    let is_video = lower.starts_with("video/");
    let is_audio = lower.starts_with("audio/");
    if !is_video && !is_audio {
        return (None, None);
    }

    let codecs_raw = mime_type
        .split(';')
        .find_map(|part| {
            let trimmed = part.trim();
            let (k, v) = trimmed.split_once('=')?;
            if k.trim().eq_ignore_ascii_case("codecs") {
                Some(v.trim().trim_matches('"').trim_matches('\''))
            } else {
                None
            }
        })
        .unwrap_or("");

    let codecs: Vec<&str> = codecs_raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    if is_audio {
        let acodec = codecs
            .first()
            .map(|s| (*s).to_string())
            .unwrap_or_else(|| "unknown".to_string());
        return (None, Some(acodec));
    }

    let vcodec = codecs
        .first()
        .map(|s| (*s).to_string())
        .unwrap_or_else(|| "unknown".to_string());
    let acodec = codecs.get(1).map(|s| (*s).to_string());
    (Some(vcodec), acodec)
}

fn innertube_to_media_info(resp: InnertubePlayerResponse) -> Option<MediaInfo> {
    let status = resp
        .playability_status
        .as_ref()
        .and_then(|s| s.status.as_deref())?;
    if !status.eq_ignore_ascii_case("OK") {
        return None;
    }

    let details = resp.video_details?;
    let streaming = resp.streaming_data?;

    let mut all_formats: Vec<YtDlpFormat> = Vec::new();
    let duration_seconds = parse_f64(details.length_seconds.as_ref());

    for fmt in streaming
        .formats
        .into_iter()
        .flatten()
        .chain(streaming.adaptive_formats.into_iter().flatten())
    {
        let Some(mime) = fmt.mime_type.as_deref() else {
            continue;
        };
        let (vcodec, acodec) = parse_mime_codecs(mime);
        if vcodec.is_none() && acodec.is_none() {
            continue;
        }
        let bps = parse_f64(fmt.average_bitrate.as_ref())
            .or_else(|| parse_f64(fmt.bitrate.as_ref()));
        let kbps = bps.map(|b| b / 1000.0);
        let content_len = parse_u64(fmt.content_length.as_ref());
        let approx_len = match (content_len, bps, duration_seconds) {
            (Some(_), _, _) => None,
            (None, Some(b), Some(dur)) if b > 0.0 && dur > 0.0 => {
                Some(((b * dur) / 8.0).round() as u64)
            }
            _ => None,
        };

        let is_audio_only = vcodec.is_none() && acodec.is_some();
        all_formats.push(YtDlpFormat {
            vcodec,
            acodec,
            width: fmt.width,
            height: fmt.height,
            fps: fmt.fps,
            asr: fmt.audio_sample_rate,
            audio_channels: fmt.audio_channels,
            abr: if is_audio_only {
                kbps.and_then(serde_json::Number::from_f64).map(Value::Number)
            } else {
                None
            },
            tbr: kbps.and_then(serde_json::Number::from_f64).map(Value::Number),
            filesize: content_len.map(|v| Value::Number(v.into())),
            filesize_approx: approx_len.map(|v| Value::Number(v.into())),
        });
    }

    if all_formats.is_empty() {
        return None;
    }

    let microformat = resp
        .microformat
        .and_then(|m| m.player_microformat_renderer);
    let upload_date = microformat
        .as_ref()
        .and_then(|m| m.upload_date.clone().or_else(|| m.publish_date.clone()));
    let uploader = details
        .author
        .or_else(|| microformat.and_then(|m| m.owner_channel_name));

    let thumbnails = details.thumbnail.and_then(|t| t.thumbnails);
    let yt_result = YtDlpResult {
        title: details.title,
        id: details.video_id,
        extractor: Some("youtube".to_string()),
        extractor_key: Some("Youtube".to_string()),
        duration: details.length_seconds,
        uploader,
        channel: None,
        artist: None,
        album: None,
        upload_date,
        description: details.short_description,
        thumbnail: None,
        thumbnails,
        formats: Some(all_formats),
    };

    build_media_info_from_yt_dlp(yt_result).ok()
}

async fn probe_youtube_fast(video_id: &str) -> Option<MediaInfo> {
    let client = shared_http_client()?;
    let payload = json!({
        "videoId": video_id,
        "context": {
            "client": {
                "clientName": "ANDROID_VR",
                "clientVersion": "1.71.26",
                "deviceMake": "Oculus",
                "deviceModel": "Quest 3",
                "osName": "Android",
                "osVersion": "12L",
                "hl": "ja",
                "gl": "JP"
            }
        },
        "contentCheckOk": true,
        "racyCheckOk": true
    });

    let response = client
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header(
            "User-Agent",
            "com.google.android.apps.youtube.vr.oculus/1.71.26 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
        )
        .header("X-YouTube-Client-Name", "28")
        .header("X-YouTube-Client-Version", "1.71.26")
        .json(&payload)
        .send()
        .await
        .ok()?;

    if !response.status().is_success() {
        return None;
    }

    let parsed: InnertubePlayerResponse = response.json().await.ok()?;
    innertube_to_media_info(parsed)
}

fn build_media_info_from_yt_dlp(parsed: YtDlpResult) -> Result<MediaInfo, String> {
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
        let left_audio_only = matches!(left.vcodec.as_deref(), None | Some("none"));
        let right_audio_only = matches!(right.vcodec.as_deref(), None | Some("none"));
        right_audio_only.cmp(&left_audio_only).then_with(|| {
            let labr = parse_f64(left.abr.as_ref())
                .or_else(|| parse_f64(left.tbr.as_ref()))
                .unwrap_or(0.0);
            let rabr = parse_f64(right.abr.as_ref())
                .or_else(|| parse_f64(right.tbr.as_ref()))
                .unwrap_or(0.0);
            rabr.partial_cmp(&labr).unwrap_or(std::cmp::Ordering::Equal)
        })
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

async fn run_yt_dlp_probe(
    yt_dlp: &PathBuf,
    deno_path: Option<&PathBuf>,
    url: &str,
    skip_youtube_js: bool,
) -> Result<MediaInfo, String> {
    let mut args = vec![
        "--ignore-config".to_string(),
        "--dump-single-json".to_string(),
        "--skip-download".to_string(),
        "--no-check-formats".to_string(),
        "--no-warnings".to_string(),
    ];
    if skip_youtube_js {
        args.push("--extractor-args".to_string());
        args.push("youtube:player_skip=js".to_string());
    } else if let Some(deno) = deno_path {
        args.push("--js-runtimes".to_string());
        args.push(format!("deno:{}", deno.to_string_lossy()));
    }
    args.push("--no-playlist".to_string());
    args.push("--".to_string());
    args.push(url.to_string());

    let (stdout, _) = capture_process(yt_dlp, &args, 32 * 1024 * 1024, Duration::from_secs(60)).await?;
    let parsed: YtDlpResult = serde_json::from_str(&stdout)
        .map_err(|_| "yt-dlpから動画・音声情報を読み取れませんでした。".to_string())?;
    build_media_info_from_yt_dlp(parsed)
}

pub async fn probe_media_url(
    app: &AppHandle,
    cache: &ToolCache,
    probe_cache: &ProbeCache,
    raw_url: &str,
) -> Result<MediaInfo, String> {
    let url = validated_media_url(raw_url)?;

    if let Some(cached) = probe_cache.get(&url).await {
        return Ok(cached);
    }

    if let Some(video_id) = extract_youtube_video_id(&url) {
        if let Some(info) = probe_youtube_fast(&video_id).await {
            probe_cache.insert(url, info.clone()).await;
            return Ok(info);
        }
    }

    let (yt_dlp_res, deno_path) = tokio::join!(
        resolve_binary(app, cache, ToolName::YtDlp),
        bundled_deno_path(app, cache),
    );
    let yt_dlp = yt_dlp_res?;

    let info = if is_youtube_url(&url) {
        match run_yt_dlp_probe(&yt_dlp, None, &url, true).await {
            Ok(info) => info,
            Err(_) => run_yt_dlp_probe(&yt_dlp, deno_path.as_ref(), &url, false).await?,
        }
    } else {
        run_yt_dlp_probe(&yt_dlp, deno_path.as_ref(), &url, false).await?
    };

    probe_cache.insert(url, info.clone()).await;
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_youtube_video_ids() {
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL12345")
                .as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_video_id("https://youtu.be/dQw4w9WgXcQ?t=42").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/shorts/dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_video_id("https://music.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/playlist?list=PL12345"),
            None
        );
        assert_eq!(
            extract_youtube_video_id("https://soundcloud.com/artist/track"),
            None
        );
    }

    #[test]
    fn parses_mime_codecs_accurately() {
        assert_eq!(
            parse_mime_codecs(r#"video/mp4; codecs="avc1.640028""#),
            (Some("avc1.640028".to_string()), None)
        );
        assert_eq!(
            parse_mime_codecs(r#"video/mp4; codecs="avc1.42001E, mp4a.40.2""#),
            (
                Some("avc1.42001E".to_string()),
                Some("mp4a.40.2".to_string())
            )
        );
        assert_eq!(
            parse_mime_codecs(r#"audio/webm; codecs="opus""#),
            (None, Some("opus".to_string()))
        );
    }

    #[test]
    fn converts_innertube_response_to_media_info() {
        let sample = json!({
            "playabilityStatus": { "status": "OK" },
            "videoDetails": {
                "videoId": "dQw4w9WgXcQ",
                "title": "Sample Video",
                "lengthSeconds": "213",
                "author": "Sample Channel",
                "shortDescription": "Demo description",
                "thumbnail": {
                    "thumbnails": [{ "url": "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg" }]
                }
            },
            "microformat": {
                "playerMicroformatRenderer": {
                    "publishDate": "2024-05-12"
                }
            },
            "streamingData": {
                "formats": [
                    {
                        "mimeType": "video/mp4; codecs=\"avc1.42001E, mp4a.40.2\"",
                        "width": 640,
                        "height": 360,
                        "fps": 30,
                        "bitrate": 500000,
                        "contentLength": "10000000"
                    }
                ],
                "adaptiveFormats": [
                    {
                        "mimeType": "video/mp4; codecs=\"avc1.640028\"",
                        "width": 1920,
                        "height": 1080,
                        "fps": 60,
                        "bitrate": 4500000,
                        "contentLength": "80000000"
                    },
                    {
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 160000,
                        "audioSampleRate": "48000",
                        "audioChannels": 2,
                        "contentLength": "4000000"
                    }
                ]
            }
        });

        let parsed: InnertubePlayerResponse = serde_json::from_value(sample).unwrap();
        let info = innertube_to_media_info(parsed).expect("expected MediaInfo");
        assert_eq!(info.file_name, "Sample Video");
        assert_eq!(info.format_name, "YOUTUBE");
        assert_eq!(info.duration_seconds, Some(213.0));
        assert_eq!(info.file_size, 84_000_000);
        assert_eq!(info.tags.artist, "Sample Channel");
        assert_eq!(info.tags.year, "2024");
        assert_eq!(info.tags.comment, "Demo description");
        assert!(info.has_artwork);

        let video = info.video.expect("video summary");
        assert_eq!(video.codec, "avc1.640028");
        assert_eq!(video.width, Some(1920));
        assert_eq!(video.height, Some(1080));
        assert_eq!(video.frame_rate, Some(60.0));

        let audio = info.audio.expect("audio summary");
        assert_eq!(audio.codec, "opus");
        assert_eq!(audio.sample_rate, Some(48000));
        assert_eq!(audio.channels, Some(2));
    }

    #[test]
    fn rejects_unplayable_innertube_response() {
        let sample = json!({
            "playabilityStatus": { "status": "LOGIN_REQUIRED" }
        });
        let parsed: InnertubePlayerResponse = serde_json::from_value(sample).unwrap();
        assert!(innertube_to_media_info(parsed).is_none());
    }

    #[tokio::test]
    async fn caches_probed_media_info() {
        let cache = ProbeCache::default();
        let sample = MediaInfo {
            file_path: None,
            file_name: "Cached".to_string(),
            file_size: 1234,
            duration_seconds: Some(10.0),
            format_name: "YOUTUBE".to_string(),
            tags: MediaMetadata {
                title: "Cached".to_string(),
                artist: String::new(),
                album: String::new(),
                year: String::new(),
                comment: String::new(),
                track: String::new(),
            },
            video: None,
            audio: None,
            has_artwork: false,
            artwork_stream_index: None,
        };
        cache
            .insert("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(), sample)
            .await;
        let hit = cache
            .get("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
            .await
            .expect("cache hit");
        assert_eq!(hit.file_name, "Cached");
    }
}
