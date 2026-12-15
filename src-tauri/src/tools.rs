use std::collections::HashMap;
use std::env;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use sha2::{Digest, Sha256};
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
    deno: RwLock<Option<Option<PathBuf>>>,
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

    pub async fn get_deno(&self) -> Option<Option<PathBuf>> {
        self.deno.read().await.clone()
    }

    pub async fn set_deno(&self, path: Option<PathBuf>) {
        *self.deno.write().await = Some(path);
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

    tokio::time::timeout(Duration::from_secs(15), fut)
        .await
        .ok()
        .flatten()
}

async fn candidate_might_exist(candidate: &Path) -> bool {
    if candidate.components().count() <= 1 {
        return true;
    }
    tokio::fs::metadata(candidate)
        .await
        .map(|meta| meta.is_file())
        .unwrap_or(false)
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
        if !candidate_might_exist(&candidate).await {
            continue;
        }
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

pub async fn bundled_deno_path(app: &AppHandle, cache: &ToolCache) -> Option<PathBuf> {
    if let Some(cached) = cache.get_deno().await {
        return cached;
    }

    let mut candidates = Vec::new();
    if let Ok(configured) = env::var("METROCONVERTER_DENO_PATH") {
        let trimmed = configured.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed));
        }
    }
    candidates.extend(tool_resource_candidates(app, "deno").await);
    candidates.push(PathBuf::from(executable_name("deno")));
    if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from("/opt/homebrew/bin/deno"));
        candidates.push(PathBuf::from("/usr/local/bin/deno"));
    }

    for candidate in candidates {
        if !candidate_might_exist(&candidate).await {
            continue;
        }
        if read_version_line(&candidate, &["--version"]).await.is_some() {
            cache.set_deno(Some(candidate.clone())).await;
            return Some(candidate);
        }
    }
    cache.set_deno(None).await;
    None
}

fn format_process_error(status: ExitStatus, stdout: &str, stderr: &str) -> String {
    let stderr_trimmed = stderr.trim();
    if !stderr_trimmed.is_empty() {
        return stderr_trimmed.to_string();
    }

    let stdout_trimmed = stdout.trim();
    if !stdout_trimmed.is_empty() {
        let last_lines: Vec<&str> = stdout_trimmed
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .rev()
            .take(3)
            .collect();
        let joined: String = last_lines.into_iter().rev().collect::<Vec<_>>().join(" / ");
        if !joined.is_empty() {
            return joined;
        }
    }

    if let Some(code) = status.code() {
        return format!("コマンドの実行に失敗しました (終了コード {code})。");
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return format!("コマンドの実行が中断されました (シグナル {signal})。");
        }
    }

    "コマンドの実行に失敗しました。".to_string()
}

pub async fn capture_process(
    command: &Path,
    args: &[String],
    max_output_bytes: usize,
    timeout: Duration,
) -> Result<(String, String), String> {
    capture_process_with_allowed_codes(command, args, max_output_bytes, timeout, &[]).await
}

async fn capture_process_with_allowed_codes(
    command: &Path,
    args: &[String],
    max_output_bytes: usize,
    timeout: Duration,
    allowed_exit_codes: &[i32],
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
                    return Err("コマンドの出力が上限を超えました。".to_string());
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
                    return Err("コマンドの出力が上限を超えました。".to_string());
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

        let code_allowed = status
            .code()
            .is_some_and(|code| allowed_exit_codes.contains(&code));

        if status.success() || code_allowed {
            Ok((stdout, stderr))
        } else {
            Err(format_process_error(status, &stdout, &stderr))
        }
    };

    match tokio::time::timeout(timeout, collect).await {
        Ok(res) => res,
        Err(_) => {
            let _ = child.kill().await;
            Err("コマンドの実行がタイムアウトしました。".to_string())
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

fn extract_release_tag_from_location(location: &str) -> Option<String> {
    let (_, after) = location.split_once("/releases/tag/")?;
    let tag = after
        .split(['?', '#', '/'])
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    Some(tag.to_string())
}

async fn fetch_latest_yt_dlp_tag(timeout: Duration) -> Option<String> {
    if let Ok(no_redirect_client) = reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("17-MetroConverter")
        .build()
    {
        if let Ok(resp) = no_redirect_client
            .head("https://github.com/yt-dlp/yt-dlp/releases/latest")
            .send()
            .await
        {
            if let Some(location) = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
            {
                if let Some(tag) = extract_release_tag_from_location(location) {
                    return Some(tag);
                }
            }
        }
    }

    let client = reqwest::Client::builder()
        .timeout(timeout)
        .user_agent("17-MetroConverter")
        .build()
        .ok()?;

    let response = client
        .get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .ok()?;

    if !response.status().is_success() {
        return None;
    }

    let parsed: GithubReleaseResponse = response.json().await.ok()?;
    parsed
        .tag_name
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

async fn get_yt_dlp_update_info(installed: &ToolInfo) -> YtDlpUpdateInfo {
    let Some(raw_tag) = fetch_latest_yt_dlp_tag(Duration::from_secs(8)).await else {
        return YtDlpUpdateInfo {
            latest_version: String::new(),
            update_available: false,
            checked: false,
        };
    };

    let latest_version = raw_tag.trim().trim_start_matches('v').to_string();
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
    let (ffmpeg, ffprobe, yt_dlp, _deno) = tokio::join!(
        get_tool_info(app, cache, ToolName::Ffmpeg),
        get_tool_info(app, cache, ToolName::Ffprobe),
        get_tool_info(app, cache, ToolName::YtDlp),
        bundled_deno_path(app, cache),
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

fn yt_dlp_release_asset_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "yt-dlp_macos"
    } else if cfg!(target_os = "windows") {
        "yt-dlp.exe"
    } else if cfg!(target_arch = "aarch64") {
        "yt-dlp_linux_aarch64"
    } else {
        "yt-dlp_linux"
    }
}

fn parse_sha256_checksum(checksums_text: &str, asset_name: &str) -> Option<String> {
    for line in checksums_text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(filename) = parts.next() else {
            continue;
        };
        if parts.next().is_some() {
            continue;
        }
        if filename.trim_start_matches('*') == asset_name
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

async fn replace_file_atomically(tmp_path: &Path, target_path: &Path) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        tokio::fs::rename(tmp_path, target_path)
            .await
            .map_err(|e| format!("yt-dlp の配置に失敗しました: {e}"))
    }

    #[cfg(windows)]
    {
        let backup_path = target_path.with_extension("exe.old");
        if backup_path.exists() {
            let _ = tokio::fs::remove_file(&backup_path).await;
        }
        let had_existing = target_path.exists();
        if had_existing {
            tokio::fs::rename(target_path, &backup_path)
                .await
                .map_err(|e| format!("既存の yt-dlp を退避できませんでした: {e}"))?;
        }
        match tokio::fs::rename(tmp_path, target_path).await {
            Ok(()) => {
                if had_existing {
                    let _ = tokio::fs::remove_file(&backup_path).await;
                }
                Ok(())
            }
            Err(err) => {
                if had_existing {
                    let _ = tokio::fs::rename(&backup_path, target_path).await;
                }
                Err(format!("yt-dlp の配置に失敗しました: {err}"))
            }
        }
    }
}

async fn download_and_install_yt_dlp(
    target_path: &Path,
    previous_version: &str,
) -> Result<YtDlpUpdateResult, String> {
    let raw_tag = fetch_latest_yt_dlp_tag(Duration::from_secs(15))
        .await
        .ok_or_else(|| "最新の yt-dlp リリース情報を取得できませんでした。".to_string())?;
    let latest_version = raw_tag.trim().trim_start_matches('v');

    if compare_yt_dlp_versions(previous_version, latest_version) != std::cmp::Ordering::Less {
        return Ok(YtDlpUpdateResult {
            updated: false,
            version: previous_version.to_string(),
        });
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .user_agent("17-MetroConverter")
        .build()
        .map_err(|e| format!("HTTP クライアントの初期化に失敗しました: {e}"))?;

    let asset_name = yt_dlp_release_asset_name();
    let checksums_url = format!(
        "https://github.com/yt-dlp/yt-dlp/releases/download/{raw_tag}/SHA2-256SUMS"
    );
    let checksums_resp = client
        .get(&checksums_url)
        .send()
        .await
        .map_err(|e| format!("チェックサムの取得に失敗しました: {e}"))?;
    if !checksums_resp.status().is_success() {
        return Err(format!(
            "チェックサムの取得に失敗しました (HTTP {})。",
            checksums_resp.status().as_u16()
        ));
    }
    let checksums_text = checksums_resp
        .text()
        .await
        .map_err(|e| format!("チェックサムの読み取りに失敗しました: {e}"))?;
    let expected_hash = parse_sha256_checksum(&checksums_text, asset_name).ok_or_else(|| {
        format!("リリース {raw_tag} の {asset_name} 用 SHA-256 チェックサムが見つかりませんでした。")
    })?;

    let asset_url = format!(
        "https://github.com/yt-dlp/yt-dlp/releases/download/{raw_tag}/{asset_name}"
    );
    let binary_resp = client
        .get(&asset_url)
        .send()
        .await
        .map_err(|e| format!("yt-dlp のダウンロードに失敗しました: {e}"))?;
    if !binary_resp.status().is_success() {
        return Err(format!(
            "yt-dlp のダウンロードに失敗しました (HTTP {})。",
            binary_resp.status().as_u16()
        ));
    }
    let binary_bytes = binary_resp
        .bytes()
        .await
        .map_err(|e| format!("yt-dlp の受信に失敗しました: {e}"))?;

    let actual_hash = sha256_hex(&binary_bytes);
    if actual_hash != expected_hash {
        return Err("ダウンロードした yt-dlp の SHA-256 チェックサムが一致しません。".to_string());
    }

    let parent = target_path
        .parent()
        .ok_or_else(|| "ツール保存先フォルダーを特定できませんでした。".to_string())?;
    tokio::fs::create_dir_all(parent)
        .await
        .map_err(|e| format!("ツール保存先を作成できませんでした: {e}"))?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let tmp_name = if cfg!(target_os = "windows") {
        format!("yt-dlp.tmp.{}.{stamp}.exe", std::process::id())
    } else {
        format!("yt-dlp.tmp.{}.{stamp}", std::process::id())
    };
    let tmp_path = parent.join(tmp_name);

    if let Err(err) = tokio::fs::write(&tmp_path, &binary_bytes).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(format!("yt-dlp の一時保存に失敗しました: {err}"));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(err) = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o755))
        {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(format!("yt-dlp の実行権限を設定できませんでした: {err}"));
        }
    }

    let verified_version = match read_version_line(&tmp_path, &["--version"]).await {
        Some(ver) => ver,
        None => {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(
                "ダウンロードした yt-dlp の動作確認に失敗しました。".to_string(),
            );
        }
    };

    if let Err(err) = replace_file_atomically(&tmp_path, target_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err);
    }

    Ok(YtDlpUpdateResult {
        updated: compare_yt_dlp_versions(previous_version, &verified_version)
            == std::cmp::Ordering::Less,
        version: verified_version,
    })
}

pub async fn perform_yt_dlp_update(
    app: &AppHandle,
    cache: &ToolCache,
) -> Result<YtDlpUpdateResult, String> {
    let command = resolve_binary(app, cache, ToolName::YtDlp).await?;
    let previous_version = read_version_line(&command, &["--version"])
        .await
        .ok_or_else(|| "現在の yt-dlp バージョンを確認できません。".to_string())?;

    let resolved_path = resolve_executable_on_path(&command);
    let managed_path = managed_yt_dlp_path(app);

    let mut is_managed_or_bundled = false;
    if let Some(ref managed) = managed_path {
        let resolved_managed = std::fs::canonicalize(managed).unwrap_or_else(|_| managed.clone());
        if paths_match(&resolved_path, &resolved_managed) {
            is_managed_or_bundled = true;
        }
    }
    if !is_managed_or_bundled {
        for bundled in tool_resource_candidates(app, "yt-dlp").await {
            let resolved_bundled =
                std::fs::canonicalize(&bundled).unwrap_or_else(|_| bundled.clone());
            if paths_match(&resolved_path, &resolved_bundled) {
                is_managed_or_bundled = true;
                break;
            }
        }
    }

    if is_managed_or_bundled {
        if let Some(writable_path) = managed_path {
            let result = download_and_install_yt_dlp(&writable_path, &previous_version).await?;
            cache.remove(ToolName::YtDlp).await;
            let _ = resolve_binary(app, cache, ToolName::YtDlp).await;
            return Ok(result);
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
                &["upgrade".into(), "yt-dlp".into()],
                4 * 1024 * 1024,
                Duration::from_secs(300),
            )
            .await?;
        }
    } else {
        capture_process_with_allowed_codes(
            &command,
            &["-U".into()],
            1024 * 1024,
            Duration::from_secs(300),
            &[100],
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

    #[test]
    fn extracts_release_tag_from_redirect_location() {
        assert_eq!(
            extract_release_tag_from_location(
                "https://github.com/yt-dlp/yt-dlp/releases/tag/2026.03.17"
            ),
            Some("2026.03.17".to_string())
        );
        assert_eq!(
            extract_release_tag_from_location("/yt-dlp/yt-dlp/releases/tag/2026.03.17?foo=bar"),
            Some("2026.03.17".to_string())
        );
        assert_eq!(
            extract_release_tag_from_location("https://github.com/yt-dlp/yt-dlp/releases"),
            None
        );
    }

    #[test]
    fn parses_sha256_checksum_lines() {
        let sample = "\
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  yt-dlp_macos
ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789 *yt-dlp.exe
not-a-hash  yt-dlp_linux
";
        assert_eq!(
            parse_sha256_checksum(sample, "yt-dlp_macos"),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string())
        );
        assert_eq!(
            parse_sha256_checksum(sample, "yt-dlp.exe"),
            Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".to_string())
        );
        assert_eq!(parse_sha256_checksum(sample, "yt-dlp_linux"), None);
        assert_eq!(parse_sha256_checksum(sample, "missing"), None);
    }

    #[test]
    fn computes_expected_sha256_hex() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
