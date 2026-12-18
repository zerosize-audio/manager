//! Plugin file operations that may need administrator rights.
//!
//! Each operation is tried as the user first. The ones the system refuses for lack of
//! permission (a system-wide plugin folder, or a user folder an installer left owned by
//! an administrator) are written into one script and run with the system's own
//! permission prompt, once per install: the password dialog on macOS, polkit on Linux,
//! UAC on Windows.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    /// Put `src` (a bundle or file) at `dest`, replacing what is there.
    Replace { src: PathBuf, dest: PathBuf },
    /// Delete a bundle or file.
    Remove(PathBuf),
}

/// What runs the operations the user may not do: [`elevated`] in the app.
pub type Elevate<'a> = &'a mut dyn FnMut(&[Op]) -> Result<(), String>;

fn sibling(dest: &Path, suffix: &str) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn remove_path(p: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
        Ok(_) => std::fs::remove_file(p),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(src)?;
    #[cfg(unix)]
    if meta.is_symlink() {
        return std::os::unix::fs::symlink(std::fs::read_link(src)?, dst);
    }
    if meta.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            copy_tree(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dst).map(|_| ())
    }
}

/// Runs one operation as the user. A failed replace leaves the old plugin in place: the
/// new one is copied beside it first.
fn run_direct(op: &Op) -> std::io::Result<()> {
    match op {
        Op::Replace { src, dest } => {
            if let Some(dir) = dest.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let fresh = sibling(dest, ".zsm-new");
            remove_path(&fresh)?;
            if let Err(e) = copy_tree(src, &fresh) {
                let _ = remove_path(&fresh);
                return Err(e);
            }
            remove_path(dest)?;
            std::fs::rename(&fresh, dest)
        }
        Op::Remove(p) => remove_path(p),
    }
}

/// Runs `ops` in order, handing the ones refused for lack of permission to `elevate`
/// together, after the rest.
pub fn apply(ops: &[Op], elevate: Elevate) -> Result<(), String> {
    let mut refused = Vec::new();
    for op in ops {
        match run_direct(op) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => refused.push(op.clone()),
            Err(e) => {
                let p = match op {
                    Op::Replace { dest, .. } => dest,
                    Op::Remove(p) => p,
                };
                return Err(format!("{}: {e}", crate::platform::shown(p)));
            }
        }
    }
    if refused.is_empty() {
        Ok(())
    } else {
        elevate(&refused)
    }
}

/// Clears macOS's quarantine flag, so hosts load the plugins without Gatekeeper's
/// "cannot be opened" dialog. Nothing to do elsewhere.
pub fn unquarantine(paths: &[PathBuf]) {
    if cfg!(target_os = "macos") {
        for p in paths {
            let _ = Command::new("/usr/bin/xattr")
                .args(["-dr", "com.apple.quarantine"])
                .arg(p)
                .output();
        }
    }
}

// ------------------------------------------------------------------ scripts

fn sh_quote(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', r"'\''"))
}

/// The operations as a POSIX shell script (macOS and Linux).
pub fn sh_script(ops: &[Op], macos: bool) -> String {
    let mut s = String::from("#!/bin/sh\nset -e\numask 022\n");
    for op in ops {
        match op {
            Op::Replace { src, dest } => {
                let fresh = sibling(dest, ".zsm-new");
                let (q_src, q_dest, q_fresh) = (sh_quote(src), sh_quote(dest), sh_quote(&fresh));
                if let Some(dir) = dest.parent() {
                    s += &format!("mkdir -p {}\n", sh_quote(dir));
                }
                s += &format!("rm -rf {q_fresh}\ncp -R {q_src} {q_fresh}\n");
                s += &format!("chmod -R a+rX {q_fresh}\nrm -rf {q_dest}\nmv {q_fresh} {q_dest}\n");
                if macos {
                    s += &format!("xattr -dr com.apple.quarantine {q_dest} 2>/dev/null || true\n");
                }
            }
            Op::Remove(p) => s += &format!("rm -rf {}\n", sh_quote(p)),
        }
    }
    s
}

fn ps_quote(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "''"))
}

/// The operations as a PowerShell script (Windows).
pub fn ps_script(ops: &[Op]) -> String {
    let mut s = String::from("$ErrorActionPreference = 'Stop'\n");
    for op in ops {
        match op {
            Op::Replace { src, dest } => {
                let fresh = sibling(dest, ".zsm-new");
                let (q_src, q_dest, q_fresh) = (ps_quote(src), ps_quote(dest), ps_quote(&fresh));
                if let Some(dir) = dest.parent() {
                    s += &format!(
                        "New-Item -ItemType Directory -Force -Path {} | Out-Null\n",
                        ps_quote(dir)
                    );
                }
                s += &format!(
                    "if (Test-Path -LiteralPath {q_fresh}) {{ Remove-Item -LiteralPath {q_fresh} -Recurse -Force }}\n\
                     Copy-Item -LiteralPath {q_src} -Destination {q_fresh} -Recurse\n\
                     if (Test-Path -LiteralPath {q_dest}) {{ Remove-Item -LiteralPath {q_dest} -Recurse -Force }}\n\
                     Move-Item -LiteralPath {q_fresh} -Destination {q_dest}\n\
                     Get-ChildItem -LiteralPath {q_dest} -Recurse -File | Unblock-File\n\
                     if (Test-Path -LiteralPath {q_dest} -PathType Leaf) {{ Unblock-File -LiteralPath {q_dest} }}\n"
                );
            }
            Op::Remove(p) => {
                let q = ps_quote(p);
                s += &format!(
                    "if (Test-Path -LiteralPath {q}) {{ Remove-Item -LiteralPath {q} -Recurse -Force }}\n"
                );
            }
        }
    }
    s
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A command for `powershell -EncodedCommand`: base64 of its UTF-16LE text, which needs
/// no quoting on the command line.
fn ps_encoded(cmd: &str) -> String {
    let bytes: Vec<u8> = cmd.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

fn applescript_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Runs `ops` with administrator rights, behind the system's permission prompt.
pub fn elevated(ops: &[Op]) -> Result<(), String> {
    let dir = crate::platform::cache_dir().join("elevated");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let denied = "administrator permission was not given".to_owned();

    if cfg!(windows) {
        let script = dir.join("install.ps1");
        std::fs::write(&script, ps_script(ops)).map_err(|e| e.to_string())?;
        let inner = format!(
            "$p = Start-Process -FilePath powershell.exe -Verb RunAs -Wait -PassThru -WindowStyle Hidden \
             -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',{}; exit $p.ExitCode",
            ps_quote(Path::new(&format!("\"{}\"", script.display())))
        );
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
            &ps_encoded(&inner),
        ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // no console window
        }
        let out = cmd.output().map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&script);
        return if out.status.success() {
            Ok(())
        } else if String::from_utf8_lossy(&out.stderr).contains("canceled") {
            Err(denied)
        } else {
            Err("the administrator install did not finish".into())
        };
    }

    let script = dir.join("install.sh");
    let macos = cfg!(target_os = "macos");
    std::fs::write(&script, sh_script(ops, macos)).map_err(|e| e.to_string())?;
    let out = if macos {
        let source = format!(
            "do shell script \"/bin/sh \" & quoted form of {} with prompt {} with administrator privileges",
            applescript_string(&script.to_string_lossy()),
            applescript_string(
                "Zerosize Audio needs an administrator to install plugins for all users."
            ),
        );
        Command::new("/usr/bin/osascript")
            .args(["-e", &source])
            .output()
    } else {
        Command::new("pkexec").arg("/bin/sh").arg(&script).output()
    };
    let _ = std::fs::remove_file(&script);
    match out {
        Ok(o) if o.status.success() => Ok(()),
        // osascript: -128 is "User canceled"; pkexec: 126 dismissed, 127 not authorised.
        Ok(o)
            if String::from_utf8_lossy(&o.stderr).contains("-128")
                || matches!(o.status.code(), Some(126 | 127)) && !macos =>
        {
            Err(denied)
        }
        Ok(o) => Err(format!(
            "the administrator install failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !macos => Err(
            "this folder needs administrator rights, and pkexec is not installed; \
             choose THIS USER in settings"
                .into(),
        ),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        // "hi" in UTF-16LE.
        assert_eq!(ps_encoded("hi"), "aABpAA==");
    }

    #[test]
    fn quotes_awkward_paths() {
        assert_eq!(sh_quote(Path::new("/a/it's here")), r"'/a/it'\''s here'");
        assert_eq!(
            ps_quote(Path::new(r"C:\Users\O'Neil")),
            r"'C:\Users\O''Neil'"
        );
        assert_eq!(applescript_string(r#"a"b\c"#), r#""a\"b\\c""#);
        let ps = ps_script(&[Op::Remove(PathBuf::from(r"C:\x\VXT Emulator.vst3"))]);
        assert!(ps.contains(r"Remove-Item -LiteralPath 'C:\x\VXT Emulator.vst3' -Recurse -Force"));
    }

    /// The shell script does what the direct path does: run it without elevation on
    /// folders we may write.
    #[cfg(unix)]
    #[test]
    fn the_shell_script_replaces_and_removes() {
        let base = tempfile::tempdir().unwrap();
        let src = base.path().join("src/VXT Emulator.vst3");
        write(&src.join("Contents/x86_64-linux/VXT Emulator.so"), "new");
        let dest = base.path().join("it's plugins/VXT Emulator.vst3");
        write(&dest.join("Contents/x86_64-linux/old.so"), "old");
        let gone = base.path().join("it's plugins/ZS-16.clap");
        write(&gone, "x");

        let script = base.path().join("s.sh");
        let ops = [
            Op::Replace {
                src: src.clone(),
                dest: dest.clone(),
            },
            Op::Remove(gone.clone()),
        ];
        std::fs::write(&script, sh_script(&ops, false)).unwrap();
        let st = Command::new("/bin/sh").arg(&script).status().unwrap();
        assert!(st.success());
        assert_eq!(
            std::fs::read_to_string(dest.join("Contents/x86_64-linux/VXT Emulator.so")).unwrap(),
            "new"
        );
        assert!(!dest.join("Contents/x86_64-linux/old.so").exists());
        assert!(!sibling(&dest, ".zsm-new").exists());
        assert!(!gone.exists());
        assert!(sh_script(&ops, true).contains("xattr -dr com.apple.quarantine"));
    }

    /// Refused operations go to the elevator together; the rest run directly.
    #[cfg(unix)]
    #[test]
    fn hands_refused_operations_to_the_elevator() {
        use std::os::unix::fs::PermissionsExt;
        if unsafe { libc_geteuid() } == 0 {
            return; // root may write anywhere: nothing would be refused
        }
        let base = tempfile::tempdir().unwrap();
        let src = base.path().join("a.clap");
        write(&src, "x");
        let locked = base.path().join("locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        let open = base.path().join("open");

        let ops = [
            Op::Replace {
                src: src.clone(),
                dest: locked.join("a.clap"),
            },
            Op::Replace {
                src: src.clone(),
                dest: open.join("a.clap"),
            },
        ];
        let mut handed = Vec::new();
        apply(&ops, &mut |o| {
            handed.extend_from_slice(o);
            Ok(())
        })
        .unwrap();
        // A declined prompt fails the install.
        let declined = apply(&ops[..1], &mut |_| Err("no".into()));
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(handed, [ops[0].clone()]);
        assert!(open.join("a.clap").exists());
        assert_eq!(declined.unwrap_err(), "no");
    }

    #[cfg(unix)]
    unsafe extern "C" {
        #[link_name = "geteuid"]
        fn libc_geteuid() -> u32;
    }
}
