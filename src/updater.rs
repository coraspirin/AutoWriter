//! GitHub Releases üzerinden güncelleme kontrolü, indirme ve kurulum.
//!
//! Akış: `check_for_update` -> `download` (SHA-256 doğrulamalı) ->
//! `install_and_restart` (çalışan exe `.old` olarak yeniden adlandırılır, yeni
//! exe yerine konur, yeni süreç `--updated-from-pid` ile başlatılır). Yeni
//! süreç `finish_pending_update` ile eskisinin kapanmasını bekler ve `.old`
//! dosyasını siler.

use std::fs;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

use crate::config::{APP_VERSION, GITHUB_REPO};

const USER_AGENT: &str = "AutoWriter-Updater";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_CHUNK_BYTES: usize = 256 * 1024;
const WAIT_TIMEOUT_MS: u32 = 15_000;
const OLD_DELETE_TRIES: u32 = 100;
const OLD_DELETE_DELAY: Duration = Duration::from_millis(300);

/// Yeni sürece "eski süreç şu PID; kapanmasını bekle" demek için kullanılır.
pub const UPDATED_FROM_PID_ARG: &str = "--updated-from-pid";

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub page_url: String,
    pub notes: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub asset_sha256: Option<String>,
}

#[derive(Deserialize)]
struct RawRelease {
    #[serde(default)]
    tag_name: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Deserialize)]
struct RawAsset {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    browser_download_url: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    digest: Option<String>,
}

/// "v1.2.3" -> [1, 2, 3]. Sayı olmayan kısımlar ("-beta") atılır.
pub fn parse_version(text: &str) -> Vec<u32> {
    let cleaned = text.trim().trim_start_matches(['v', 'V']);
    let mut parts = Vec::new();
    for piece in cleaned.split('.') {
        let digits: String = piece.chars().take_while(|c| c.is_ascii_digit()).collect();
        match digits.parse::<u32>() {
            Ok(n) => parts.push(n),
            Err(_) => break,
        }
    }
    parts
}

/// Eksik bileşenleri sıfırla doldurarak karşılaştırır.
pub fn is_newer(remote: &str, local: &str) -> bool {
    let mut remote = parse_version(remote);
    let mut local = parse_version(local);
    let width = remote.len().max(local.len());
    remote.resize(width, 0);
    local.resize(width, 0);
    remote > local
}

/// Release JSON'unu çözer; `.exe` varlığı yoksa veya JSON bozuksa `None`.
pub fn parse_release(json: &str) -> Option<ReleaseInfo> {
    let raw: RawRelease = serde_json::from_str(json).ok()?;
    let asset = raw.assets.into_iter().find(|a| {
        a.name
            .as_deref()
            .is_some_and(|n| n.to_lowercase().ends_with(".exe"))
    })?;
    let asset_url = asset.browser_download_url?;
    let asset_sha256 = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(str::to_lowercase);
    let tag = raw.tag_name.unwrap_or_default();
    Some(ReleaseInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        page_url: raw
            .html_url
            .unwrap_or_else(|| format!("https://github.com/{GITHUB_REPO}/releases")),
        notes: raw.body.unwrap_or_default().trim().to_string(),
        asset_name: asset.name.unwrap_or_default(),
        asset_url,
        asset_size: asset.size.unwrap_or(0),
        asset_sha256,
        tag,
    })
}

/// Exe olarak yayımlanmış sürümde kurulum yapılabilir; debug derlemede değil.
pub fn can_self_install() -> bool {
    !cfg!(debug_assertions)
}

/// `ProxyServer` değerinden (`host:port` veya `http=h:p;https=h:p`) ureq için
/// proxy adresi çıkarır. https girdisi tercih edilir, yoksa http, yoksa düz adres.
fn parse_proxy_server(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let pick = |scheme: &str| {
        value.split(';').find_map(|part| {
            let (key, addr) = part.split_once('=')?;
            key.trim().eq_ignore_ascii_case(scheme).then(|| addr.trim())
        })
    };
    let addr = if value.contains('=') {
        pick("https").or_else(|| pick("http"))?
    } else {
        value
    };
    if addr.is_empty() {
        return None;
    }
    Some(if addr.contains("://") {
        addr.to_string()
    } else {
        format!("http://{addr}")
    })
}

/// Windows Internet Ayarları'ndaki sistem proxy'si (PAC/WPAD desteklenmez).
fn system_proxy() -> Option<ureq::Proxy> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    let key = winreg::RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Internet Settings",
            KEY_READ,
        )
        .ok()?;
    let enabled: u32 = key.get_value("ProxyEnable").ok()?;
    if enabled != 1 {
        return None;
    }
    let server: String = key.get_value("ProxyServer").ok()?;
    ureq::Proxy::new(&parse_proxy_server(&server)?).ok()
}

/// Ortak ayarlar: Windows sertifika deposu ve (ortam değişkeni yoksa) sistem proxy'si.
fn base_config() -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    let proxy = ureq::Proxy::try_from_env().or_else(system_proxy);
    ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .proxy(proxy)
        .user_agent(USER_AGENT)
}

fn agent() -> ureq::Agent {
    base_config()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .build()
        .into()
}

/// İndirme için: toplam süre sınırı yok; bağlanma ve her okuma ayrı ayrı 15 sn
/// (Python'daki `urlopen(timeout=15)` gibi), yavaş bağlantılar da güncelleyebilsin.
fn download_agent() -> ureq::Agent {
    base_config()
        .timeout_global(None)
        .timeout_connect(Some(REQUEST_TIMEOUT))
        .timeout_per_read(Some(REQUEST_TIMEOUT))
        .build()
        .into()
}

fn fetch_latest_release() -> Result<Option<ReleaseInfo>, String> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let fail = |e: &dyn std::fmt::Display| format!("Güncelleme bilgisi alınamadı: {e}");
    let mut response = agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| fail(&e))?;
    let text = response.body_mut().read_to_string().map_err(|e| fail(&e))?;
    Ok(parse_release(&text))
}

pub fn check_for_update() -> Result<Option<ReleaseInfo>, String> {
    Ok(fetch_latest_release()?.filter(|r| is_newer(&r.version, APP_VERSION)))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Exe'yi geçici klasöre indirir ve özetini doğrular.
pub fn download(rel: &ReleaseInfo, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("AutoWriterUpdate");
    fs::create_dir_all(&dir).map_err(|e| format!("İndirme başarısız: {e}"))?;
    let target = dir.join(format!("AutoWriter-{}.exe", rel.version));
    let partial = target.with_extension("part");

    let (received, digest) = match download_to(rel, &partial, &mut progress) {
        Ok(v) => v,
        Err(e) => {
            let _ = fs::remove_file(&partial);
            return Err(format!("İndirme başarısız: {e}"));
        }
    };

    if rel.asset_size != 0 && received != rel.asset_size {
        let _ = fs::remove_file(&partial);
        return Err("İndirilen dosya eksik, tekrar deneyin.".to_string());
    }
    if let Some(expected) = &rel.asset_sha256 {
        if &digest != expected {
            let _ = fs::remove_file(&partial);
            return Err("İndirilen dosya doğrulanamadı (SHA-256 uyuşmuyor).".to_string());
        }
    }
    fs::rename(&partial, &target).map_err(|e| {
        let _ = fs::remove_file(&partial);
        format!("İndirme başarısız: {e}")
    })?;
    Ok(target)
}

fn download_to(
    rel: &ReleaseInfo,
    partial: &Path,
    progress: &mut impl FnMut(u64, u64),
) -> Result<(u64, String), String> {
    let mut response = download_agent()
        .get(&rel.asset_url)
        .header("Accept", "application/octet-stream")
        .call()
        .map_err(|e| e.to_string())?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&n| n != 0)
        .unwrap_or(rel.asset_size);
    let mut reader = response.body_mut().as_reader();
    let mut output = fs::File::create(partial).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; DOWNLOAD_CHUNK_BYTES];
    let mut received = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        output.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        hasher.update(&buf[..n]);
        received += n as u64;
        progress(received, total);
    }
    output.flush().map_err(|e| e.to_string())?;
    Ok((received, hex(&hasher.finalize())))
}

/// Çalışan exe'yi yenisiyle değiştirir ve yeni süreci başlatır. Çağıran taraf
/// bu fonksiyondan sonra uygulamayı kapatmalıdır.
pub fn install_and_restart(new_exe: &Path) -> Result<(), String> {
    if !can_self_install() {
        return Err("Otomatik kurulum yalnızca exe sürümünde çalışır.".to_string());
    }
    let replace_failed = |e: std::io::Error| {
        format!("Uygulama dosyası değiştirilemedi ({e}). Klasöre yazma izni olmayabilir.")
    };
    let current = std::env::current_exe().map_err(replace_failed)?;
    let old = old_path(&current);

    match fs::remove_file(&old) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(replace_failed(e)),
        _ => {}
    }
    // Farklı sürücüdeki %TEMP% için önce exe'nin yanına kopyala; aynı klasörde
    // yeniden adlandırma atomiktir.
    let staged = staged_path(&current);
    let _ = fs::remove_file(&staged);
    if let Err(e) = fs::copy(new_exe, &staged) {
        let _ = fs::remove_file(&staged);
        return Err(replace_failed(e));
    }
    if let Err(e) = fs::rename(&current, &old) {
        let _ = fs::remove_file(&staged);
        return Err(replace_failed(e));
    }

    if let Err(e) = fs::rename(&staged, &current) {
        // Geri al: eski exe yerine dönsün ki uygulama bozulmasın.
        let _ = fs::rename(&old, &current);
        let _ = fs::remove_file(&staged);
        return Err(format!("Yeni sürüm yerleştirilemedi: {e}"));
    }

    Command::new(&current)
        .arg(UPDATED_FROM_PID_ARG)
        .arg(std::process::id().to_string())
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map_err(|e| format!("Yeni sürüm başlatılamadı: {e}"))?;
    Ok(())
}

fn old_path(exe: &Path) -> PathBuf {
    with_suffix(exe, ".old")
}

fn staged_path(exe: &Path) -> PathBuf {
    with_suffix(exe, ".new")
}

fn with_suffix(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    exe.with_file_name(name)
}

/// `--updated-from-pid N` değerini çıkarır; yoksa/bozuksa `None`.
fn pid_from_args(args: &[String]) -> Option<u32> {
    let index = args.iter().position(|a| a == UPDATED_FROM_PID_ARG)?;
    args.get(index + 1)?.parse().ok()
}

/// Yeni sürecin başında çağrılır: eski süreç kapanana kadar bekler ve geride
/// kalan `.old` dosyasını siler.
pub fn finish_pending_update(args: &[String]) {
    if let Some(pid) = pid_from_args(args) {
        wait_for_process_exit(pid);
    }
    if !can_self_install() {
        return;
    }
    let Ok(current) = std::env::current_exe() else {
        return;
    };
    let old = old_path(&current);
    // Python (PyInstaller onefile) sürümünden gelindiğinde eski exe'yi tutan
    // başlatıcı süreç, pencereli süreçten birkaç saniye sonra kapanır; silme
    // arka planda denenmeye devam eder ki açılış beklemesin.
    std::thread::spawn(move || {
        for _ in 0..OLD_DELETE_TRIES {
            match fs::remove_file(&old) {
                Ok(()) => return,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                Err(_) => std::thread::sleep(OLD_DELETE_DELAY),
            }
        }
    });
}

fn wait_for_process_exit(pid: u32) {
    // SAFETY: handle yalnızca bu fonksiyonda kullanılır ve hemen kapatılır.
    unsafe {
        // Açılamıyorsa süreç zaten kapanmıştır.
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            return;
        };
        WaitForSingleObject(handle, WAIT_TIMEOUT_MS);
        let _ = CloseHandle(handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "tag_name": "v2.0.0",
        "html_url": "https://github.com/x/y/releases/tag/v2.0.0",
        "body": "  notlar  ",
        "assets": [
            {"name": "notes.txt", "browser_download_url": "https://e/notes.txt", "size": 1},
            {"name": "AutoWriter.EXE", "browser_download_url": "https://e/AutoWriter.EXE",
             "size": 1234, "digest": "sha256:ABC"}
        ]
    }"#;

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("v1.2.3"), vec![1, 2, 3]);
        assert_eq!(parse_version("v2.0.0-beta"), vec![2, 0, 0]);
    }

    #[test]
    fn compares_versions_with_zero_padding() {
        assert!(is_newer("2.0.0", "1.2.2"));
        assert!(!is_newer("2.0", "2.0.0"));
        assert!(is_newer("1.10.0", "1.9.9"));
    }

    #[test]
    fn parses_release_with_exe_asset() {
        let rel = parse_release(SAMPLE).unwrap();
        assert_eq!(rel.asset_name, "AutoWriter.EXE");
        assert_eq!(rel.asset_sha256.as_deref(), Some("abc"));
        assert_eq!(rel.version, "2.0.0");
        assert_eq!(rel.tag, "v2.0.0");
        assert_eq!(rel.asset_size, 1234);
        assert_eq!(rel.notes, "notlar");
    }

    #[test]
    fn release_without_exe_is_none() {
        let json = r#"{"tag_name":"v2.0.0","assets":[{"name":"notes.txt"}]}"#;
        assert!(parse_release(json).is_none());
    }

    #[test]
    fn missing_digest_gives_no_sha256() {
        let json = r#"{"tag_name":"v2.0.0","assets":[
            {"name":"a.exe","browser_download_url":"https://e/a.exe","size":5}]}"#;
        assert_eq!(parse_release(json).unwrap().asset_sha256, None);
    }

    #[test]
    fn staged_and_old_paths_sit_next_to_exe() {
        let exe = Path::new(r"C:/dir/AutoWriter.exe");
        assert_eq!(staged_path(exe), Path::new(r"C:/dir/AutoWriter.exe.new"));
        assert_eq!(old_path(exe), Path::new(r"C:/dir/AutoWriter.exe.old"));
    }

    #[test]
    fn parses_proxy_server_forms() {
        assert_eq!(
            parse_proxy_server("proxy:8080").as_deref(),
            Some("http://proxy:8080")
        );
        assert_eq!(
            parse_proxy_server("http=a:1;https=b:2").as_deref(),
            Some("http://b:2")
        );
        assert_eq!(
            parse_proxy_server("http=a:1;ftp=c:3").as_deref(),
            Some("http://a:1")
        );
        assert_eq!(parse_proxy_server("socks=a:1").as_deref(), None);
        assert_eq!(parse_proxy_server("  "), None);
        assert_eq!(
            parse_proxy_server("http://p:3128").as_deref(),
            Some("http://p:3128")
        );
    }

    #[test]
    fn pid_arg_parsing_never_panics() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(pid_from_args(&a(&["--updated-from-pid", "42"])), Some(42));
        assert_eq!(pid_from_args(&a(&["--updated-from-pid"])), None);
        assert_eq!(pid_from_args(&a(&["--updated-from-pid", "x"])), None);
        assert_eq!(pid_from_args(&a(&[])), None);
    }
}
