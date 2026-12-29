//! Looks for a newer version on GitHub and, on Windows, puts it in place.
//! Nothing about the person or their pictures is sent; it only reads the public list of releases.

use crate::app::Msg;
use eframe::egui;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, SystemTime};

pub const THIS: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/antnsn/sloppcrop/releases/latest";
const RELEASES: &str = "https://github.com/antnsn/sloppcrop/releases";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Far more than an installer should ever be.
const TOO_BIG: u64 = 200 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub version: String,
    /// What the Windows installer must add up to (SHA-256), if there is one.
    pub sum: Option<String>,
}

impl Found {
    // Addresses are put together here rather than taken from the answer, so they can only point to this project.
    pub fn page(&self) -> String {
        format!("{RELEASES}/tag/v{}", self.version)
    }
    fn setup(&self) -> String {
        setup_name(&self.version)
    }
    /// Whether the app can do it all by itself; otherwise the person gets the download page.
    pub fn can_install(&self) -> bool {
        self.sum.is_some() && installed()
    }
}

fn setup_name(version: &str) -> String {
    format!("SloppCrop-{version}-windows-setup.exe")
}

/// Put here by our installer, and not just a program file someone has built or copied.
fn installed() -> bool {
    cfg!(windows) && std::env::current_exe().is_ok_and(|e| e.with_file_name("unins000.exe").exists())
}

/// Only plain versions such as 1.2.3 count.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit()))).collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// Reads GitHub's answer. None if it isn't newer than `this`.
pub fn read(answer: &str, this: &str) -> Result<Option<Found>, String> {
    let v: serde_json::Value = serde_json::from_str(answer).map_err(|e| e.to_string())?;
    let version = v["tag_name"].as_str().and_then(|t| t.strip_prefix('v')).ok_or("The answer from GitHub made no sense")?;
    let new = numbers(version).ok_or("The answer from GitHub made no sense")?;
    if Some(new) <= numbers(this) {
        return Ok(None);
    }
    let name = setup_name(version);
    let sum = v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == name.as_str());
    let sum = sum.and_then(|a| a["digest"].as_str()?.strip_prefix("sha256:")).filter(|s| s.len() == 64).map(str::to_lowercase);
    Ok(Some(Found { version: version.into(), sum }))
}

fn web() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    // The computer's own list of whom to trust, so it also works on company networks.
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(10 * 60)))
        .user_agent("SloppCrop")
        .build()
        .into()
}

fn check() -> Result<Option<Found>, String> {
    let mut answer = web().get(LATEST).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
    read(&answer.body_mut().read_to_string().map_err(|e| e.to_string())?, THIS)
}

/// The person asked.
pub fn check_now(tx: Sender<Msg>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let _ = tx.send(Msg::Checked { asked: true, result: check() });
        ctx.request_repaint();
    });
}

/// Looks once a day for as long as the app runs, whenever `on` says so.
pub fn watch(on: Arc<AtomicBool>, tx: Sender<Msg>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let _ = std::fs::remove_dir_all(folder()); // Left from the last update.
        std::thread::sleep(Duration::from_secs(10));
        let mut last: Option<SystemTime> = None;
        loop {
            // By the clock on the wall: a sleeping computer doesn't count the hours.
            let due = last.is_none_or(|t| t.elapsed().unwrap_or(DAY) >= DAY);
            if due && on.load(Ordering::Relaxed) {
                last = Some(SystemTime::now());
                if tx.send(Msg::Checked { asked: false, result: check() }).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

fn folder() -> PathBuf {
    std::env::temp_dir().join("SloppCrop-update")
}

/// Takes in the installer, and keeps it only if it is exactly the one GitHub told of.
pub fn take(mut from: impl Read, sum: &str) -> Result<Vec<u8>, String> {
    let mut data = vec![];
    from.by_ref().take(TOO_BIG).read_to_end(&mut data).map_err(|e| e.to_string())?;
    let got: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if got == sum { Ok(data) } else { Err("The download was damaged".into()) }
}

pub fn download(found: Found, tx: Sender<Msg>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let get = || {
            let url = format!("{RELEASES}/download/v{}/{}", found.version, found.setup());
            let answer = web().get(&url).call().map_err(|e| e.to_string())?;
            let data = take(answer.into_body().into_reader(), found.sum.as_deref().unwrap_or_default())?;
            std::fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
            let file = folder().join(found.setup());
            std::fs::write(&file, data).map_err(|e| e.to_string())?;
            Ok(file)
        };
        let _ = tx.send(Msg::Downloaded(get()));
        ctx.request_repaint();
    });
}

/// Starts the installer, which waits for this copy to close and then starts the new one.
pub fn install(setup: &std::path::Path) -> Result<(), String> {
    std::process::Command::new(setup)
        // The choices about sign-in and the desktop were made the first time and may have changed since: leave them.
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1", "/MERGETASKS=!startup,!desktopicon"])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
