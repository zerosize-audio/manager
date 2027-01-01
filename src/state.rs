//! What the manager has installed, and its settings, kept as JSON in its config folder.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::catalog::Synth;
use crate::platform::{self, Format, Os, Platform};

/// One installed synth.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub tag: String,
    /// Plugin bundles or files, as absolute paths.
    pub plugins: Vec<PathBuf>,
    /// The synth's folder under the shared data root, if it has extra files.
    pub data_dir: Option<PathBuf>,
    /// The files the manager put in `data_dir`, relative to it. Only these are removed:
    /// the folder also holds the user's own presets.
    pub data_files: Vec<PathBuf>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub installed: BTreeMap<String, Record>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// What these settings have been brought up to; see [`Settings::migrate`]. Missing in
    /// files from before it existed.
    #[serde(default)]
    pub version: u32,
    /// Install for this user, or for everyone (with the system's permission prompt).
    pub scope: Scope,
    /// Every synth follows its pre-releases.
    pub prereleases: bool,
    /// Synths that follow their pre-releases, by repository.
    pub prerelease_synths: BTreeSet<String>,
    pub auto_update_manager: bool,
    /// Formats to install; the others are skipped.
    pub formats: BTreeSet<Format>,
    /// Folders chosen instead of the per-user defaults.
    pub plugin_dirs: BTreeMap<Format, PathBuf>,
    pub theme: Theme,
}

/// The app's colours: black on white, light on near-black, or as the system is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Light,
    Dark,
    System,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            scope: Scope::recommended(Platform::current().os),
            prereleases: false,
            prerelease_synths: BTreeSet::new(),
            auto_update_manager: true,
            formats: Format::ALL.into_iter().collect(),
            plugin_dirs: BTreeMap::new(),
            theme: Theme::Light,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    #[default]
    User,
    AllUsers,
}

impl Scope {
    /// Where plugins go unless the user says otherwise: the folders hosts scan without
    /// being told. On Windows that is only `Program Files\Common Files`: the per-user
    /// folders the VST3 and CLAP specifications name are seldom scanned.
    pub const fn recommended(os: Os) -> Self {
        match os {
            Os::Windows => Self::AllUsers,
            Os::MacOs | Os::Linux => Self::User,
        }
    }
}

/// The current [`Settings::version`].
pub const SETTINGS_VERSION: u32 = 1;

/// Where an install goes.
#[derive(Clone, Debug)]
pub struct Targets {
    pub plugin_dirs: BTreeMap<Format, PathBuf>,
    pub data_root: PathBuf,
}

impl Settings {
    /// Brings settings saved by an older manager up to date; true when they changed.
    ///
    /// 1: Windows installs went to the per-user folders, which hosts don't scan by
    /// default, and nobody could have chosen them: they were the default. They now go to
    /// `Program Files\Common Files`, unless a folder was chosen by hand.
    pub fn migrate(&mut self, os: Os) -> bool {
        if self.version >= SETTINGS_VERSION {
            return false;
        }
        if self.version < 1
            && os == Os::Windows
            && self.scope == Scope::User
            && self.plugin_dirs.is_empty()
        {
            self.scope = Scope::AllUsers;
        }
        self.version = SETTINGS_VERSION;
        true
    }

    pub fn targets(&self, platform: Platform) -> Targets {
        let plugin_dirs = platform
            .formats()
            .iter()
            .filter(|f| self.formats.contains(f))
            .filter_map(|&f| {
                let dir = self
                    .plugin_dirs
                    .get(&f)
                    .cloned()
                    .or_else(|| match self.scope {
                        Scope::User => platform::user_plugin_dir(platform.os, f),
                        Scope::AllUsers => platform::system_plugin_dirs(platform.os, f)
                            .into_iter()
                            .next(),
                    })?;
                Some((f, dir))
            })
            .collect();
        Targets {
            plugin_dirs,
            data_root: platform::data_root(),
        }
    }
}

fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Writes `value` to a temporary file and renames it over `path`.
pub fn save<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(tmp, path)
}

pub fn state_path() -> PathBuf {
    platform::config_dir().join("installed.json")
}

pub fn settings_path() -> PathBuf {
    platform::config_dir().join("settings.json")
}

pub fn load_state() -> State {
    load(&state_path())
}

pub fn load_settings() -> Settings {
    load(&settings_path())
}

/// Where plugins of `format` can be: the chosen folder, then this user's and all users'.
pub fn plugin_dirs(format: Format, os: Os, targets: &Targets) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = targets
        .plugin_dirs
        .get(&format)
        .cloned()
        .into_iter()
        .collect();
    dirs.extend(platform::user_plugin_dir(os, format));
    dirs.extend(platform::system_plugin_dirs(os, format));
    dirs
}

/// Whether, and which version of, a synth is on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installed {
    No,
    Version(String),
    /// Its plugins are there, but the manager did not put them there.
    Unknown,
}

/// Looks at the disk: a record whose plugins have all been deleted counts as not
/// installed, and plugins the manager does not know of count as an unknown version.
pub fn detect(synth: &Synth, record: Option<&Record>, os: Os, targets: &Targets) -> Installed {
    if let Some(r) = record
        && r.plugins.iter().any(|p| p.exists())
    {
        return Installed::Version(r.tag.clone());
    }
    for f in Format::ALL {
        for dir in plugin_dirs(f, os, targets) {
            for name in &synth.plugins {
                if dir.join(format!("{name}.{}", f.ext())).exists() {
                    return Installed::Unknown;
                }
            }
        }
    }
    Installed::No
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth() -> Synth {
        Synth {
            repo: "digicore".into(),
            name: "digicore".into(),
            description: String::new(),
            screenshot_url: None,
            plugins: vec!["digicore".into()],
            formerly: Vec::new(),
            kind: crate::catalog::Kind::Synth,
            html_url: String::new(),
            os_url: None,
            release: None,
            pre_release: None,
            changelog: Vec::new(),
            versions: Vec::new(),
        }
    }

    #[test]
    fn detects_records_and_hand_installed_plugins() {
        let dir = tempfile::tempdir().unwrap();
        let clap = dir.path().join("clap");
        std::fs::create_dir_all(&clap).unwrap();
        let targets = Targets {
            plugin_dirs: [(Format::Clap, clap.clone())].into(),
            data_root: dir.path().join("data"),
        };
        assert_eq!(detect(&synth(), None, Os::Linux, &targets), Installed::No);

        std::fs::write(clap.join("digicore.clap"), b"x").unwrap();
        assert_eq!(
            detect(&synth(), None, Os::Linux, &targets),
            Installed::Unknown
        );

        let record = Record {
            tag: "v0.1.4".into(),
            plugins: vec![clap.join("digicore.clap")],
            ..Record::default()
        };
        assert_eq!(
            detect(&synth(), Some(&record), Os::Linux, &targets),
            Installed::Version("v0.1.4".into())
        );
        std::fs::remove_file(clap.join("digicore.clap")).unwrap();
        assert_eq!(
            detect(&synth(), Some(&record), Os::Linux, &targets),
            Installed::No
        );
    }

    #[test]
    fn settings_choose_the_formats_and_folders() {
        let mut s = Settings::default();
        let linux = Platform {
            os: Os::Linux,
            arch: platform::Arch::X86_64,
        };
        let t = s.targets(linux);
        assert_eq!(
            t.plugin_dirs.keys().copied().collect::<Vec<_>>(),
            [Format::Vst3, Format::Clap]
        );
        s.formats.remove(&Format::Vst3);
        s.plugin_dirs.insert(Format::Clap, "/opt/clap".into());
        let t = s.targets(linux);
        assert_eq!(
            t.plugin_dirs,
            [(Format::Clap, PathBuf::from("/opt/clap"))].into()
        );
    }

    #[test]
    fn all_users_installs_to_the_system_folders() {
        let s = Settings {
            scope: Scope::AllUsers,
            ..Settings::default()
        };
        let mac = Platform {
            os: Os::MacOs,
            arch: platform::Arch::Aarch64,
        };
        let t = s.targets(mac);
        assert_eq!(
            t.plugin_dirs[&Format::Au],
            PathBuf::from("/Library/Audio/Plug-Ins/Components")
        );
        assert_eq!(
            t.plugin_dirs[&Format::Vst3],
            PathBuf::from("/Library/Audio/Plug-Ins/VST3")
        );
        let linux = Platform {
            os: Os::Linux,
            arch: platform::Arch::X86_64,
        };
        assert_eq!(
            s.targets(linux).plugin_dirs[&Format::Clap],
            PathBuf::from("/usr/lib/clap")
        );
        // An explicit folder still wins.
        let mut s = s;
        s.plugin_dirs.insert(Format::Clap, "/opt/clap".into());
        assert_eq!(
            s.targets(linux).plugin_dirs[&Format::Clap],
            PathBuf::from("/opt/clap")
        );
    }

    #[test]
    fn windows_installs_move_to_the_folders_hosts_scan() {
        assert_eq!(Scope::recommended(Os::Windows), Scope::AllUsers);
        assert_eq!(Scope::recommended(Os::MacOs), Scope::User);
        // Saved by an older manager: the per-user default, never chosen.
        let old = r#"{"scope": "User", "auto_update_manager": true}"#;
        let mut s: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(s.version, 0);
        assert!(s.migrate(Os::Windows));
        assert_eq!((s.scope, s.version), (Scope::AllUsers, SETTINGS_VERSION));
        // Once done, a later choice of THIS USER stays.
        s.scope = Scope::User;
        assert!(!s.migrate(Os::Windows));
        assert_eq!(s.scope, Scope::User);
        // A folder chosen by hand keeps its scope; other systems keep theirs.
        let mut s: Settings = serde_json::from_str(old).unwrap();
        s.plugin_dirs.insert(Format::Vst3, r"D:\VST3".into());
        s.migrate(Os::Windows);
        assert_eq!(s.scope, Scope::User);
        let mut s: Settings = serde_json::from_str(old).unwrap();
        assert!(s.migrate(Os::MacOs));
        assert_eq!(s.scope, Scope::User);
    }

    #[test]
    fn the_theme_is_light_unless_chosen() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.theme, Theme::Light);
        let s: Settings = serde_json::from_str(r#"{"theme": "System"}"#).unwrap();
        assert_eq!(s.theme, Theme::System);
    }

    #[test]
    fn settings_survive_a_round_trip_and_missing_fields() {
        let s: Settings = serde_json::from_str(r#"{"prereleases": true}"#).unwrap();
        assert!(s.prereleases && s.auto_update_manager);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a/settings.json");
        save(&p, &s).unwrap();
        assert_eq!(load::<Settings>(&p), s);
    }
}
