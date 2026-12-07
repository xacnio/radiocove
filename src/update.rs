//! In-app updater, compatible with the `latest.json` and signatures earlier releases already use.

use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
    time::Duration,
};

use anyhow::{anyhow, bail, Context as _};
use base64::Engine as _;
use serde_json::Value;

const RELEASES: &str = "https://github.com/xacnio/radiocove/releases";
const API: &str = "https://api.github.com/repos/xacnio/radiocove/releases";
const CONFIG: &str = include_str!("../packaging/bundle.json");
pub const RELAUNCH: &str = "RADIOCOVE_RELAUNCH";

// The bundler overwrites this with the package type it is building.
#[used]
#[no_mangle]
static mut __TAURI_BUNDLE_TYPE: &str = "__TAURI_BUNDLE_TYPE_VAR_UNK";

static EXECUTABLE: OnceLock<PathBuf> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq)]
enum Installer {
    Nsis,
    Msi,
    App,
    AppImage,
    Deb,
    Rpm,
}

#[derive(Clone)]
pub struct Package {
    installer: Installer,
    url: String,
    signature: String,
}

#[derive(Clone)]
pub struct Update {
    pub version: String,
    pub notes: String,
    pub page: String,
    /// None when this copy was not installed from a package, so it cannot replace itself.
    pub package: Option<Package>,
}

pub enum After {
    Quit,
    Restart,
}

/// Call before anything can replace the running file.
pub fn remember_executable() {
    if let Ok(path) = std::env::current_exe() {
        let _ = EXECUTABLE.set(path);
    }
}

fn installer() -> Option<Installer> {
    // Volatile, because the value changes after compilation.
    let marker = unsafe { std::ptr::read_volatile(std::ptr::addr_of!(__TAURI_BUNDLE_TYPE)) };
    match marker.strip_prefix("__TAURI_BUNDLE_TYPE_VAR_") {
        Some("NSS") => Some(Installer::Nsis),
        Some("MSI") => Some(Installer::Msi),
        Some("APP") => Some(Installer::AppImage),
        Some("DEB") => Some(Installer::Deb),
        Some("RPM") => Some(Installer::Rpm),
        _ if cfg!(target_os = "macos") && bundle().is_some() => Some(Installer::App),
        _ => None,
    }
}

fn bundle() -> Option<PathBuf> {
    EXECUTABLE
        .get()?
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .map(Path::to_path_buf)
}

pub fn numbers(version: &str) -> Vec<u32> {
    version
        .trim_start_matches('v')
        .split(['.', '-', '+'])
        .map_while(|part| part.parse().ok())
        .collect()
}

pub fn client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("radiocove")
        .connect_timeout(Duration::from_secs(15))
        .build()
}

fn package(manifest: &Value) -> Option<Package> {
    let installer = installer()?;
    let os = if cfg!(target_os = "macos") { "darwin" } else { std::env::consts::OS };
    let arch = std::env::consts::ARCH;
    let kind = match installer {
        Installer::Nsis => "nsis",
        Installer::Msi => "msi",
        Installer::App => "app",
        Installer::AppImage => "appimage",
        Installer::Deb => "deb",
        Installer::Rpm => "rpm",
    };
    let entry = [format!("{os}-{arch}-{kind}"), format!("{os}-{arch}")]
        .iter()
        .find_map(|target| manifest["platforms"].get(target))?;
    Some(Package {
        installer,
        url: entry["url"].as_str()?.to_owned(),
        signature: entry["signature"].as_str()?.to_owned(),
    })
}

pub async fn check() -> anyhow::Result<Option<Update>> {
    let client = client()?;
    let response = client
        .get(format!("{RELEASES}/latest/download/latest.json"))
        .timeout(Duration::from_secs(15))
        .send()
        .await?;
    if matches!(response.status().as_u16(), 403 | 404) {
        return Ok(None);
    }
    let manifest: Value = serde_json::from_slice(&response.error_for_status()?.bytes().await?)?;
    let version = manifest["version"]
        .as_str()
        .context("update manifest has no version")?
        .trim_start_matches('v')
        .to_owned();
    if numbers(&version) <= numbers(env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    // The manifest is written before CI finishes the release notes.
    let release = match client
        .get(format!("{API}/tags/v{version}"))
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
    {
        Ok(response) => response
            .bytes()
            .await
            .ok()
            .and_then(|body| serde_json::from_slice::<Value>(&body).ok()),
        Err(_) => None,
    };
    let notes = release
        .as_ref()
        .and_then(|release| release["body"].as_str())
        .or_else(|| manifest["notes"].as_str())
        .unwrap_or_default()
        .to_owned();
    Ok(Some(Update {
        package: package(&manifest),
        page: format!("{RELEASES}/tag/v{version}"),
        notes,
        version,
    }))
}

fn decoded(text: &str) -> anyhow::Result<String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(text.trim())?;
    Ok(String::from_utf8(bytes)?)
}

fn verify(data: &[u8], signature: &str) -> anyhow::Result<()> {
    let config: Value = serde_json::from_str(CONFIG)?;
    let key = config["plugins"]["updater"]["pubkey"]
        .as_str()
        .context("no updater public key")?;
    let key = minisign_verify::PublicKey::decode(&decoded(key)?)?;
    let signature = minisign_verify::Signature::decode(&decoded(signature)?)?;
    key.verify(data, &signature, true)
        .map_err(|error| anyhow!("update signature rejected: {error}"))
}

/// Downloads and checks the signature, reporting whole percentages.
pub async fn download(
    package: &Package,
    progress: async_channel::Sender<u8>,
) -> anyhow::Result<Vec<u8>> {
    let mut response = client()?.get(&package.url).send().await?.error_for_status()?;
    let total = response.content_length().unwrap_or(0);
    let mut data = Vec::with_capacity(total as usize);
    let mut reported = 0;
    while let Some(chunk) = tokio::time::timeout(Duration::from_secs(60), response.chunk()).await?? {
        data.extend_from_slice(&chunk);
        if total > 0 {
            let percent = (data.len() as u64 * 100 / total).min(100) as u8;
            if percent != reported {
                reported = percent;
                let _ = progress.try_send(percent);
            }
        }
    }
    verify(&data, &package.signature)?;
    Ok(data)
}

fn staged(version: &str, extension: &str, data: &[u8]) -> anyhow::Result<PathBuf> {
    let directory = tempfile::Builder::new()
        .prefix(&format!("radiocove-{}-", numbers(version).iter().map(u32::to_string).collect::<Vec<_>>().join(".")))
        .tempdir()?
        .keep();
    let path = directory.join(format!("radiocove-update.{extension}"));
    std::fs::write(&path, data)?;
    Ok(path)
}

fn run(command: &mut Command) -> anyhow::Result<()> {
    let status = command.status()?;
    if !status.success() {
        bail!("installer failed: {status}");
    }
    Ok(())
}

pub fn install(package: &Package, version: &str, data: Vec<u8>) -> anyhow::Result<After> {
    match package.installer {
        // The installer closes the app, replaces it and starts it again.
        Installer::Nsis => {
            let path = staged(version, "exe", &data)?;
            Command::new(path).args(["/P", "/UPDATE", "/R"]).spawn()?;
            Ok(After::Quit)
        }
        Installer::Msi => {
            let path = staged(version, "msi", &data)?;
            Command::new("msiexec.exe")
                .arg("/i")
                .arg(path)
                .args(["/passive", "/promptrestart", "AUTOLAUNCHAPP=True"])
                .spawn()?;
            Ok(After::Quit)
        }
        Installer::Deb => {
            let path = staged(version, "deb", &data)?;
            run(Command::new("pkexec").args(["dpkg", "-i"]).arg(path))?;
            Ok(After::Restart)
        }
        Installer::Rpm => {
            let path = staged(version, "rpm", &data)?;
            run(Command::new("pkexec").args(["rpm", "-U"]).arg(path))?;
            Ok(After::Restart)
        }
        Installer::AppImage => {
            install_appimage(&data)?;
            Ok(After::Restart)
        }
        Installer::App => {
            install_app(version, &data)?;
            Ok(After::Restart)
        }
    }
}

#[cfg(unix)]
fn install_appimage(data: &[u8]) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let target = PathBuf::from(std::env::var_os("APPIMAGE").context("APPIMAGE is not set")?);
    let mut next = target.clone().into_os_string();
    next.push(".new");
    let next = PathBuf::from(next);
    std::fs::write(&next, data)?;
    std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o755))?;
    std::fs::rename(next, target)?;
    Ok(())
}

#[cfg(not(unix))]
fn install_appimage(_: &[u8]) -> anyhow::Result<()> {
    bail!("AppImage updates need Linux")
}

fn install_app(version: &str, data: &[u8]) -> anyhow::Result<()> {
    let target = bundle().context("not running from an app bundle")?;
    let archive = staged(version, "app.tar.gz", data)?;
    let directory = archive.parent().context("no staging folder")?;
    run(Command::new("tar").arg("-xzf").arg(&archive).arg("-C").arg(directory))?;
    let next = std::fs::read_dir(directory)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .context("no app bundle in the update")?;
    let backup = directory.join("previous");
    match std::fs::rename(&target, &backup) {
        Ok(()) => {
            if let Err(error) = run(Command::new("mv").arg(&next).arg(&target)) {
                std::fs::rename(&backup, &target)?;
                return Err(error);
            }
        }
        // Applications may need an administrator.
        Err(_) => {
            let quote = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "'\\''"));
            let shell = format!(
                "rm -rf {0} && mv -f {1} {0}",
                quote(&target),
                quote(&next)
            );
            let script = format!(
                "do shell script \"{}\" with administrator privileges",
                shell.replace('\\', "\\\\").replace('"', "\\\"")
            );
            run(Command::new("osascript").arg("-e").arg(script))?;
        }
    }
    let _ = Command::new("touch").arg(&target).status();
    Ok(())
}

pub fn relaunch() -> anyhow::Result<()> {
    let mut command = match bundle() {
        Some(app) if cfg!(target_os = "macos") => {
            let mut command = Command::new("open");
            command.arg("-n").arg(app);
            command
        }
        _ => Command::new(
            std::env::var_os("APPIMAGE")
                .map(PathBuf::from)
                .or_else(|| EXECUTABLE.get().cloned())
                .context("unknown executable")?,
        ),
    };
    command.env(RELAUNCH, "1").spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_a_wrong_signature() {
        let config: Value = serde_json::from_str(CONFIG).unwrap();
        assert!(config["plugins"]["updater"]["pubkey"].is_string());
        assert!(verify(b"data", "bm90IGEgc2lnbmF0dXJl").is_err());
    }

    /// Needs the network: checks the published installer against the embedded key.
    #[tokio::test]
    #[ignore]
    async fn accepts_the_published_release() {
        let manifest: Value = serde_json::from_slice(
            &client()
                .unwrap()
                .get(format!("{RELEASES}/latest/download/latest.json"))
                .send()
                .await
                .unwrap()
                .bytes()
                .await
                .unwrap(),
        )
        .unwrap();
        let entry = &manifest["platforms"]["windows-x86_64-nsis"];
        let package = Package {
            installer: Installer::Nsis,
            url: entry["url"].as_str().unwrap().to_owned(),
            signature: entry["signature"].as_str().unwrap().to_owned(),
        };
        let (progress, percents) = async_channel::unbounded();
        let data = download(&package, progress).await.unwrap();
        assert!(data.starts_with(b"MZ"));
        let mut last = 0;
        while let Ok(percent) = percents.try_recv() {
            last = percent;
        }
        assert_eq!(last, 100);
    }
}
