//! The manager keeping itself up to date from its own GitHub releases.
//!
//! Release archives are named `zerosize-manager-<version>-<Linux|macOS|Windows>.zip` and
//! hold the program (`zerosize-manager`, `zerosize-manager.exe`) or, on macOS, the app
//! bundle `Zerosize Manager.app`.

use std::path::{Path, PathBuf};

use crate::catalog::{MANAGER_REPO, Release};
use crate::github;
use crate::http::Client;
use crate::install;
use crate::platform::Platform;
use crate::version;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// A newer manager release for this system, if there is one.
pub fn check(client: &Client, platform: Platform) -> Result<Option<Release>, String> {
    let releases = github::releases(client, MANAGER_REPO).map_err(|e| e.to_string())?;
    Ok(github::pick_release(&releases, platform, false)
        .filter(|r| version::is_newer(&r.tag, CURRENT)))
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "zerosize-manager.exe"
    } else {
        "zerosize-manager"
    }
}

/// The `.app` bundle the running program is in, on macOS.
fn app_bundle(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    (macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension()? == "app")
        .then(|| app.to_owned())
}

fn find(root: &Path, pred: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    for e in std::fs::read_dir(root).ok()?.flatten() {
        let p = e.path();
        if pred(&p) {
            return Some(p);
        }
        if p.is_dir()
            && p.extension().is_none_or(|x| x != "app")
            && let Some(f) = find(&p, pred)
        {
            return Some(f);
        }
    }
    None
}

/// Downloads `release` and puts it in place of the running program. Returns what to
/// start to run the new version.
pub fn apply(
    client: &Client,
    release: &Release,
    cache: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let dir = cache.join("self-update");
    let _ = std::fs::remove_dir_all(&dir);
    let archive = dir.join(&release.asset.name);
    client
        .download(&release.asset.url, &archive, progress)
        .map_err(|e| format!("download failed: {e}"))?;
    if let Some(sums) = &release.checksums {
        let text = client.text(&sums.url).map_err(|e| e.to_string())?;
        install::verify_sha256(&archive, &text, &release.asset.name)?;
    }
    let unpacked = dir.join("unpacked");
    install::extract(&archive, &unpacked)?;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.canonicalize().unwrap_or(exe);
    if let Some(app) = app_bundle(&exe) {
        let new_app = find(&unpacked, &|p| p.extension().is_some_and(|x| x == "app"))
            .ok_or("the update holds no app")?;
        // The running program keeps its open files; swap the bundles under it.
        let old = app.with_extension("app.old");
        let _ = std::fs::remove_dir_all(&old);
        std::fs::rename(&app, &old).map_err(|e| format!("cannot replace the app: {e}"))?;
        if let Err(e) = std::fs::rename(&new_app, &app) {
            let _ = std::fs::rename(&old, &app);
            return Err(format!("cannot replace the app: {e}"));
        }
        let _ = std::fs::remove_dir_all(&old);
        let _ = std::fs::remove_dir_all(&dir);
        return Ok(app);
    }
    let new_exe = find(&unpacked, &|p| {
        p.file_name().is_some_and(|n| n == exe_name())
    })
    .ok_or("the update holds no program")?;
    self_replace::self_replace(&new_exe).map_err(|e| format!("cannot replace the program: {e}"))?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(exe)
}

/// Starts the updated manager; the caller then closes this one.
pub fn restart(target: &Path) -> std::io::Result<()> {
    if target.extension().is_some_and(|x| x == "app") {
        std::process::Command::new("open")
            .arg("-n")
            .arg(target)
            .spawn()?;
    } else {
        std::process::Command::new(target).spawn()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_when_it_runs_from_an_app_bundle() {
        assert_eq!(
            app_bundle(Path::new(
                "/Applications/Zerosize Manager.app/Contents/MacOS/zerosize-manager"
            )),
            Some(PathBuf::from("/Applications/Zerosize Manager.app"))
        );
        assert_eq!(
            app_bundle(Path::new("/usr/local/bin/zerosize-manager")),
            None
        );
    }
}
