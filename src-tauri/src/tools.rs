use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tauri::{AppHandle, Manager};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::RwLock;

use crate::models::{MediaToolStatus, ToolInfo, YtDlpUpdateInfo, YtDlpUpdateResult};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolName {
    Ffmpeg,
    Ffprobe,
    YtDlp,
}

impl ToolName {
    pub fn executable_stem(self) -> &'static str {
        match self {
            ToolName::Ffmpeg => "ffmpeg",
            ToolName::Ffprobe => "ffprobe",
            ToolName::YtDlp => "yt-dlp",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ToolName::Ffmpeg => "FFmpeg",
            ToolName::Ffprobe => "FFprobe",
            ToolName::YtDlp => "yt-dlp",
        }
    }

    pub fn env_var(self) -> &'static str {
        match self {
            ToolName::Ffmpeg => "METROCONVERTER_FFMPEG_PATH",
            ToolName::Ffprobe => "METROCONVERTER_FFPROBE_PATH",
            ToolName::YtDlp => "METROCONVERTER_YTDLP_PATH",
        }
    }

    pub fn version_args(self) -> &'static [&'static str] {
        match self {
            ToolName::YtDlp => &["--version"],
            ToolName::Ffmpeg | ToolName::Ffprobe => &["-version"],
        }
    }
}

#[derive(Default)]
pub struct ToolCache {
    binaries: RwLock<HashMap<ToolName, PathBuf>>,
}

impl ToolCache {
    pub async fn get(&self, tool: ToolName) -> Option<PathBuf> {
        self.binaries.read().await.get(&tool).cloned()
    }

    pub async fn set(&self, tool: ToolName, path: PathBuf) {
        self.binaries.write().await.insert(tool, path);
    }

    pub async fn remove(&self, tool: ToolName) {
        self.binaries.write().await.remove(&tool);
    }
}

pub fn configure_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn platform_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

fn arch_name() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    }
}

fn executable_name(stem: &str) -> String {
    if cfg!(target_os = "windows") {
        format!("{stem}.exe")
    } else {
        stem.to_string()
    }
}

#[cfg(feature = "embedded-tools")]
mod embedded {
    use std::fs::{self, File};
    use std::io::{self, Read};
    use std::path::{Component, Path, PathBuf};

    use flate2::read::GzDecoder;
    use tauri::{AppHandle, Manager};
    use tokio::sync::OnceCell;

    const PACK_GZ: &[u8] = include_bytes!("../../resources/embedded-tools.pack.gz");
    const PACK_HASH: &str = include_str!("../../resources/embedded-tools.sha256");

    static EXTRACTED_DIR: OnceCell<PathBuf> = OnceCell::const_new();

    fn sanitize_relative_path(raw: &str) -> io::Result<PathBuf> {
        let mut clean = PathBuf::new();
        for comp in Path::new(raw).components() {
            match comp {
                Component::Normal(seg) => clean.push(seg),
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid embedded tool path",
                    ))
                }
            }
        }
        if clean.as_os_str().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "empty embedded tool path",
            ));
        }
        Ok(clean)
    }

    fn read_exact_array<const N: usize>(reader: &mut impl Read) -> io::Result<[u8; N]> {
        let mut buf = [0u8; N];
        reader.read_exact(&mut buf)?;
        Ok(buf)
    }

    fn extract_pack_blocking(base_root: PathBuf) -> io::Result<PathBuf> {
        let hash_id = PACK_HASH.trim();
        let folder_name = if hash_id.is_empty() { "default" } else { hash_id };
        let bundled_parent = base_root.join("bundled-tools");
        let target_dir = bundled_parent.join(folder_name);
        let ready_marker = target_dir.join(".ready");

        if ready_marker.is_file() {
            return Ok(target_dir);
        }

        fs::create_dir_all(&bundled_parent)?;

        // Clean up older bundle folders best-effort
        if let Ok(entries) = fs::read_dir(&bundled_parent) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path != target_dir && path.is_dir() {
                    let _ = fs::remove_dir_all(&path);
                }
            }
        }

        if target_dir.exists() {
            let _ = fs::remove_dir_all(&target_dir);
        }
        fs::create_dir_all(&target_dir)?;

        let mut decoder = GzDecoder::new(PACK_GZ);
        let magic = read_exact_array::<8>(&mut decoder)?;
        if &magic != b"MCTOOLS1" {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid embedded tools header",
            ));
        }

        let entry_count = u32::from_le_bytes(read_exact_array::<4>(&mut decoder)?);
        for _ in 0..entry_count {
            let path_len = u32::from_le_bytes(read_exact_array::<4>(&mut decoder)?) as usize;
            if path_len == 0 || path_len > 1024 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid embedded path length",
                ));
            }
            let mut path_bytes = vec![0u8; path_len];
            decoder.read_exact(&mut path_bytes)?;
            let rel_str = std::str::from_utf8(&path_bytes)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            let rel_path = sanitize_relative_path(rel_str)?;
            let file_len = u64::from_le_bytes(read_exact_array::<8>(&mut decoder)?);

            let out_path = target_dir.join(&rel_path);
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }

            let mut out_file = File::create(&out_path)?;
            let mut limited = (&mut decoder).take(file_len);
            let copied = io::copy(&mut limited, &mut out_file)?;
            if copied != file_len {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated embedded tool entry",
                ));
            }

            #[cfg(unix)]
            {
                let is_license = rel_path
                    .components()
                    .next()
                    .map(|c| c.as_os_str() == "licenses")
                    .unwrap_or(false);
                if !is_license {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(0o755));
                }
            }
        }

        fs::write(&ready_marker, hash_id.as_bytes())?;
        Ok(target_dir)
    }

    pub async fn ensure_extracted(app: &AppHandle) -> Option<PathBuf> {
        let base_root = app
            .path()
            .app_local_data_dir()
            .or_else(|_| app.path().app_data_dir())
            .unwrap_or_else(|_| std::env::temp_dir().join("17-metroconverter"));

        EXTRACTED_DIR
            .get_or_try_init(|| async move {
                tokio::task::spawn_blocking(move || extract_pack_blocking(base_root))
                    .await
                    .map_err(|e| io::Error::other(e.to_string()))?
            })
            .await
            .ok()
            .cloned()
    }
}

async fn tool_roots(app: &AppHandle) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(resource_dir) = app.path().resource_dir() {
        roots.push(resource_dir.join("tools"));
    }
    #[cfg(feature = "embedded-tools")]
    if let Some(embedded_dir) = embedded::ensure_extracted(app).await {
        roots.push(embedded_dir);
    }
    #[cfg(debug_assertions)]
    {
        let dev_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("resources")
            .join("bin");
        roots.push(dev_root);
    }
    roots
}

pub async fn tool_resource_candidates(app: &AppHandle, stem: &str) -> Vec<PathBuf> {
    let platform = platform_name();
    let arch = arch_name();
    let exe = executable_name(stem);
    let mut candidates = Vec::new();

    for root in tool_roots(app).await {
        if stem == "yt-dlp" {
            candidates.push(root.join(platform).join(&exe));
        }
        candidates.push(root.join(format!("{platform}-{arch}")).join(&exe));
    }
    candidates
}

pub fn managed_yt_dlp_path(app: &AppHandle) -> Option<PathBuf> {
    let data_dir = app.path().app_data_dir().ok()?;
    Some(data_dir.join("tools").join(executable_name("yt-dlp")))
}

async fn binary_candidates(app: &AppHandle, tool: ToolName) -> Vec<PathBuf> {
    let stem = tool.executable_stem();
    let exe = executable_name(stem);
    let mut candidates = Vec::new();

    if let Ok(configured) = env::var(tool.env_var()) {
        let trimmed = configured.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed));
        }
    }

    if tool == ToolName::YtDlp {
        if let Some(managed) = managed_yt_dlp_path(app) {
            candidates.push(managed);
        }
    }

    candidates.extend(tool_resource_candidates(app, stem).await);
    candidates.push(PathBuf::from(stem));
    if cfg!(target_os = "windows") {
        candidates.push(PathBuf::from(&exe));
        candidates.push(PathBuf::from(r"C:\ffmpeg\bin").join(&exe));
    } else if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from("/opt/homebrew/bin").join(stem));
        candidates.push(PathBuf::from("/usr/local/bin").join(stem));
    } else {
        candidates.push(PathBuf::from("/usr/bin").join(stem));
        candidates.push(PathBuf::from("/usr/local/bin").join(stem));
    }

    let mut deduped = Vec::new();
    for item in candidates {
        if !deduped.contains(&item) {
            deduped.push(item);
        }
    }
    deduped
}

pub async fn read_version_line(command: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = configure_command(command);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let fut = async {
        let output = cmd.output().await.ok()?;
        let stdout_text = String::from_utf8_lossy(&output.stdout);
        let stderr_text = String::from_utf8_lossy(&output.stderr);
        let first_line = stdout_text
            .lines()
            .chain(stderr_text.lines())
            .map(str::trim)
            .find(|line| !line.is_empty())?;
        if output.status.success() || !first_line.is_empty() {
            Some(first_line.to_string())
        } else {
            None
        }
    };

    tokio::time::timeout(Duration::from_secs(4), fut)
        .await
        .ok()
        .flatten()
}

pub async fn resolve_binary(
    app: &AppHandle,
    cache: &ToolCache,
    tool: ToolName,
) -> Result<PathBuf, String> {
    if let Some(cached) = cache.get(tool).await {
        return Ok(cached);
    }

    for candidate in binary_candidates(app, tool).await {
        if read_version_line(&candidate, tool.version_args())
            .await
            .is_some()
        {
            cache.set(tool, candidate.clone()).await;
            return Ok(candidate);
        }
    }

    Err(format!(
        "{} が見つかりません。アプリを再インストールするか、環境変数 {} に実行ファイルのパスを設定してください。",
        tool.display_name(),
        tool.env_var()
    ))
}

pub async fn bundled_deno_path(app: &AppHandle) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(configured) = env::var("METROCONVERTER_DENO_PATH") {
        let trimmed = configured.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed));
        }
    }
    candidates.extend(tool_resource_candidates(app, "deno").await);
    candidates.push(PathBuf::from(executable_name("deno")));

    for candidate in candidates {
        if read_version_line(&candidate, &["--version"]).await.is_some() {
            return Some(candidate);
        }
    }
    None
}

pub async fn capture_process(
    command: &Path,
    args: &[String],
    max_output_bytes: usize,
    timeout: Duration,
) -> Result<(String, String), String> {
    let mut cmd = configure_command(command);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("プロセスの起動に失敗しました: {err}"))?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "標準出力を取得できませんでした。".to_string())?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "標準エラー出力を取得できませんでした。".to_string())?;

    let collect = async {
        let stdout_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let read = stdout_pipe
                    .read(&mut chunk)
                    .await
                    .map_err(|e| e.to_string())?;
                if read == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..read]);
                if buf.len() > max_output_bytes {
                    return Err("メディア解析の出力が上限を超えました。".to_string());
                }
            }
            Ok::<Vec<u8>, String>(buf)
        });

        let stderr_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let read = stderr_pipe
                    .read(&mut chunk)
                    .await
                    .map_err(|e| e.to_string())?;
                if read == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..read]);
                if buf.len() > max_output_bytes {
                    return Err("メディア解析の出力が上限を超えました。".to_string());
                }
            }
            Ok::<Vec<u8>, String>(buf)
        });

        let status = child
            .wait()
            .await
            .map_err(|e| format!("プロセスの待機に失敗しました: {e}"))?;
        let stdout_bytes = stdout_task.await.map_err(|e| e.to_string())??;
        let stderr_bytes = stderr_task.await.map_err(|e| e.to_string())??;

        let stdout = String::from_utf8_lossy(&stdout_bytes).into_owned();
        let stderr = String::from_utf8_lossy(&stderr_bytes).into_owned();

        if status.success() {
            Ok((stdout, stderr))
        } else {
            let msg = stderr.trim();
            Err(if msg.is_empty() {
                "メディア解析に失敗しました。".to_string()
            } else {
                msg.to_string()
            })
        }
    };

    match tokio::time::timeout(timeout, collect).await {
        Ok(res) => res,
        Err(_) => {
            let _ = child.kill().await;
            Err("メディア解析がタイムアウトしました。".to_string())
        }
    }
}

async fn get_tool_info(app: &AppHandle, cache: &ToolCache, tool: ToolName) -> ToolInfo {
    match resolve_binary(app, cache, tool).await {
        Ok(path) => {
            let version = read_version_line(&path, tool.version_args())
                .await
                .unwrap_or_default();
            ToolInfo {
                available: true,
                version,
            }
        }
        Err(_) => ToolInfo {
            available: false,
            version: String::new(),
        },
    }
}

fn parse_yt_dlp_version(version: &str) -> Option<(u32, u32, u32)> {
    let trimmed = version.trim();
    let mut parts = trimmed.split('.');
    let year: u32 = parts.next()?.parse().ok()?;
    if !(1000..=9999).contains(&year) {
        return None;
    }
    let month: u32 = parts.next()?.parse().ok()?;
    let day_raw = parts.next()?;
    let day_digits: String = day_raw.chars().take_while(|c| c.is_ascii_digit()).collect();
    let day: u32 = day_digits.parse().ok()?;
    Some((year, month, day))
}

pub fn compare_yt_dlp_versions(current: &str, latest: &str) -> std::cmp::Ordering {
    match (
        parse_yt_dlp_version(current),
        parse_yt_dlp_version(latest),
    ) {
        (Some(cur), Some(lat)) => cur.cmp(&lat),
        _ => {
            if current.trim() == latest.trim() {
                std::cmp::Ordering::Equal
            } else {
                std::cmp::Ordering::Less
            }
        }
    }
}

#[derive(Deserialize)]
struct GithubReleaseResponse {
    tag_name: Option<String>,
}

async fn get_yt_dlp_update_info(installed: &ToolInfo) -> YtDlpUpdateInfo {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("17-MetroConverter")
        .build()
    {
        Ok(c) => c,
        Err(_) => {
            return YtDlpUpdateInfo {
                latest_version: String::new(),
                update_available: false,
                checked: false,
            }
        }
    };

    let response = match client
        .get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => resp,
        _ => {
            return YtDlpUpdateInfo {
                latest_version: String::new(),
                update_available: false,
                checked: false,
            }
        }
    };

    let parsed: GithubReleaseResponse = match response.json().await {
        Ok(body) => body,
        Err(_) => {
            return YtDlpUpdateInfo {
                latest_version: String::new(),
                update_available: false,
                checked: false,
            }
        }
    };

    let latest_version = match parsed.tag_name {
        Some(tag) if !tag.trim().is_empty() => tag.trim().trim_start_matches('v').to_string(),
        _ => {
            return YtDlpUpdateInfo {
                latest_version: String::new(),
                update_available: false,
                checked: false,
            }
        }
    };

    let update_available = installed.available
        && compare_yt_dlp_versions(&installed.version, &latest_version)
            == std::cmp::Ordering::Less;

    YtDlpUpdateInfo {
        latest_version,
        update_available,
        checked: true,
    }
}

pub async fn get_media_tool_status(app: &AppHandle, cache: &ToolCache) -> MediaToolStatus {
    let (ffmpeg, ffprobe, yt_dlp) = tokio::join!(
        get_tool_info(app, cache, ToolName::Ffmpeg),
        get_tool_info(app, cache, ToolName::Ffprobe),
        get_tool_info(app, cache, ToolName::YtDlp),
    );
    let yt_dlp_update = get_yt_dlp_update_info(&yt_dlp).await;
    MediaToolStatus {
        ffmpeg,
        ffprobe,
        yt_dlp,
        yt_dlp_update,
    }
}

fn resolve_executable_on_path(command: &Path) -> PathBuf {
    if command.components().count() > 1 {
        return std::fs::canonicalize(command).unwrap_or_else(|_| command.to_path_buf());
    }
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(command);
            if candidate.is_file() {
                return std::fs::canonicalize(&candidate).unwrap_or(candidate);
            }
        }
    }
    command.to_path_buf()
}

fn find_homebrew_command() -> Option<PathBuf> {
    if cfg!(target_os = "windows") {
        return None;
    }
    let mut candidates = Vec::new();
    if let Ok(prefix) = env::var("HOMEBREW_PREFIX") {
        if !prefix.is_empty() {
            candidates.push(PathBuf::from(prefix).join("bin").join("brew"));
        }
    }
    candidates.push(PathBuf::from("/opt/homebrew/bin/brew"));
    candidates.push(PathBuf::from("/usr/local/bin/brew"));
    candidates.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin/brew"));

    candidates.into_iter().find(|p| p.is_file())
}

fn paths_match(left: &Path, right: &Path) -> bool {
    if cfg!(target_os = "windows") {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    } else {
        left == right
    }
}

pub async fn perform_yt_dlp_update(
    app: &AppHandle,
    cache: &ToolCache,
) -> Result<YtDlpUpdateResult, String> {
    let mut command = resolve_binary(app, cache, ToolName::YtDlp).await?;
    let previous_version = read_version_line(&command, &["--version"])
        .await
        .ok_or_else(|| "現在の yt-dlp バージョンを確認できません。".to_string())?;

    let resolved_path = resolve_executable_on_path(&command);
    for bundled in tool_resource_candidates(app, "yt-dlp").await {
        let resolved_bundled = std::fs::canonicalize(&bundled).unwrap_or_else(|_| bundled.clone());
        if !paths_match(&resolved_path, &resolved_bundled) {
            continue;
        }
        if let Some(writable_path) = managed_yt_dlp_path(app) {
            if let Some(parent) = writable_path.parent() {
                tokio::fs::create_dir_all(parent)
                    .await
                    .map_err(|e| format!("ツール保存先を作成できませんでした: {e}"))?;
            }
            tokio::fs::copy(&bundled, &writable_path)
                .await
                .map_err(|e| format!("yt-dlp のコピーに失敗しました: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(
                    &writable_path,
                    std::fs::Permissions::from_mode(0o755),
                );
            }
            cache.set(ToolName::YtDlp, writable_path.clone()).await;
            command = writable_path;
            break;
        }
    }

    let is_homebrew = !cfg!(target_os = "windows")
        && resolved_path.to_string_lossy().contains("/Cellar/yt-dlp/");

    if is_homebrew {
        let brew = find_homebrew_command()
            .ok_or_else(|| "Homebrew が見つからないため、yt-dlp を更新できません。".to_string())?;
        capture_process(
            &brew,
            &["update".into(), "--quiet".into()],
            1024 * 1024,
            Duration::from_secs(300),
        )
        .await?;
        let (outdated_stdout, _) = capture_process(
            &brew,
            &[
                "outdated".into(),
                "--quiet".into(),
                "--formula".into(),
                "yt-dlp".into(),
            ],
            1024 * 1024,
            Duration::from_secs(120),
        )
        .await?;
        if !outdated_stdout.trim().is_empty() {
            capture_process(
                &brew,
                &["upgrade".into(), "--yes".into(), "yt-dlp".into()],
                4 * 1024 * 1024,
                Duration::from_secs(300),
            )
            .await?;
        }
    } else {
        capture_process(
            &command,
            &["-U".into()],
            1024 * 1024,
            Duration::from_secs(300),
        )
        .await?;
    }

    cache.remove(ToolName::YtDlp).await;
    let updated_command = resolve_binary(app, cache, ToolName::YtDlp).await?;
    let version = read_version_line(&updated_command, &["--version"])
        .await
        .ok_or_else(|| "更新後の yt-dlp バージョンを確認できません。".to_string())?;

    Ok(YtDlpUpdateResult {
        updated: compare_yt_dlp_versions(&previous_version, &version)
            == std::cmp::Ordering::Less,
        version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn compares_yt_dlp_versions_accurately() {
        assert_eq!(
            compare_yt_dlp_versions("2025.03.31", "2026.01.01"),
            Ordering::Less
        );
        assert_eq!(
            compare_yt_dlp_versions("2026.04.01", "2026.04.01"),
            Ordering::Equal
        );
        assert_eq!(
            compare_yt_dlp_versions("2026.05.10", "2026.04.01"),
            Ordering::Greater
        );
    }
}
