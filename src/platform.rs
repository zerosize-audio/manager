//! The operating system, plugin formats and the folders they install to.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Linux,
    MacOs,
    Windows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Aarch64,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    pub os: Os,
    pub arch: Arch,
}

impl Platform {
    pub fn current() -> Self {
        let os = if cfg!(target_os = "macos") {
            Os::MacOs
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Linux
        };
        let arch = if cfg!(target_arch = "x86_64") {
            Arch::X86_64
        } else if cfg!(target_arch = "aarch64") {
            Arch::Aarch64
        } else {
            Arch::Other
        };
        Self { os, arch }
    }

    pub const fn label(self) -> &'static str {
        match self.os {
            Os::Linux => "LINUX",
            Os::MacOs => "MACOS",
            Os::Windows => "WINDOWS",
        }
    }

    /// The plugin formats this system can load.
    pub fn formats(self) -> &'static [Format] {
        match self.os {
            Os::MacOs => &[Format::Vst3, Format::Clap, Format::Au],
            Os::Linux | Os::Windows => &[Format::Vst3, Format::Clap],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Format {
    Vst3,
    Clap,
    Au,
}

impl Format {
    pub const ALL: [Self; 3] = [Self::Vst3, Self::Clap, Self::Au];

    pub const fn ext(self) -> &'static str {
        match self {
            Self::Vst3 => "vst3",
            Self::Clap => "clap",
            Self::Au => "component",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Vst3 => "VST3",
            Self::Clap => "CLAP",
            Self::Au => "AU",
        }
    }

    /// The format of a plugin bundle or file, by its extension.
    pub fn of(name: &str) -> Option<Self> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        Self::ALL.into_iter().find(|f| f.ext() == ext)
    }
}

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// Where the manager installs a format for the current user. Per-user folders need no
/// administrator rights; every major host scans them.
pub fn user_plugin_dir(os: Os, format: Format) -> Option<PathBuf> {
    match (os, format) {
        (Os::Linux, Format::Vst3) => Some(home().join(".vst3")),
        (Os::Linux, Format::Clap) => Some(home().join(".clap")),
        (Os::MacOs, f) => {
            let sub = match f {
                Format::Vst3 => "VST3",
                Format::Clap => "CLAP",
                Format::Au => "Components",
            };
            Some(home().join("Library/Audio/Plug-Ins").join(sub))
        }
        (Os::Windows, Format::Vst3 | Format::Clap) => {
            // The VST3 and CLAP specifications' per-user locations.
            let local = dirs::data_local_dir().unwrap_or_else(|| home().join("AppData/Local"));
            let sub = if format == Format::Vst3 {
                "VST3"
            } else {
                "CLAP"
            };
            Some(local.join("Programs").join("Common").join(sub))
        }
        (_, Format::Au) => None,
    }
}

/// System-wide folders: the first is where ALL USERS installs go; all are checked to
/// notice plugins installed by hand.
pub fn system_plugin_dirs(os: Os, format: Format) -> Vec<PathBuf> {
    match (os, format) {
        (Os::Linux, Format::Vst3) => vec!["/usr/lib/vst3".into(), "/usr/local/lib/vst3".into()],
        (Os::Linux, Format::Clap) => vec!["/usr/lib/clap".into(), "/usr/local/lib/clap".into()],
        (Os::MacOs, f) => {
            let sub = match f {
                Format::Vst3 => "VST3",
                Format::Clap => "CLAP",
                Format::Au => "Components",
            };
            vec![PathBuf::from("/Library/Audio/Plug-Ins").join(sub)]
        }
        (Os::Windows, Format::Vst3 | Format::Clap) => {
            let common = std::env::var_os("CommonProgramFiles").map_or_else(
                || PathBuf::from(r"C:\Program Files\Common Files"),
                PathBuf::from,
            );
            vec![common.join(format.label())]
        }
        (_, Format::Au) => vec![],
    }
}

/// The synths' shared data folder (`~/.local/share/zerosize-audio`,
/// `~/Library/Application Support/zerosize-audio`, `%APPDATA%\zerosize-audio`). Each synth
/// looks for its extra files (standalone app, sound library) in a folder named after it.
pub fn data_root() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| home().join(".local/share"))
        .join("zerosize-audio")
}

/// The manager's own settings and install records.
pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| home().join(".config"))
        .join("zerosize-audio")
        .join("manager")
}

/// Downloads, screenshots and the last fetched synth list.
pub fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| home().join(".cache"))
        .join("zerosize-audio")
        .join("manager")
}

/// A path for display, with the home folder shown as `~`.
pub fn shown(p: &std::path::Path) -> String {
    p.strip_prefix(home()).map_or_else(
        |_| p.display().to_string(),
        |r| format!("~{}{}", std::path::MAIN_SEPARATOR, r.display()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_by_extension() {
        assert_eq!(Format::of("VXT Emulator.vst3"), Some(Format::Vst3));
        assert_eq!(Format::of("ZS-16.clap"), Some(Format::Clap));
        assert_eq!(Format::of("digicore.component"), Some(Format::Au));
        assert_eq!(Format::of("digicore.CLAP"), Some(Format::Clap));
        assert_eq!(Format::of("digicore-standalone"), None);
        assert_eq!(Format::of("INSTALL.txt"), None);
    }

    #[test]
    fn every_format_of_a_system_has_a_user_folder() {
        for os in [Os::Linux, Os::MacOs, Os::Windows] {
            let p = Platform {
                os,
                arch: Arch::X86_64,
            };
            for &f in p.formats() {
                assert!(user_plugin_dir(os, f).is_some(), "{os:?} {f:?}");
            }
        }
        assert!(user_plugin_dir(Os::Linux, Format::Au).is_none());
    }
}
