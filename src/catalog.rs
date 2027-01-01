//! Which synths exist: a curated catalog (names, descriptions, screenshots), merged with
//! the organisation's repositories so a new synth shows up as soon as it has a release.

use serde::{Deserialize, Serialize};

pub const ORG: &str = "zerosize-audio";
pub const MANAGER_REPO: &str = "manager";

/// The catalog as published in this repository; fetched from the default branch at run
/// time so synths can be added without a manager release, with this copy as fallback.
pub const EMBEDDED: &str = include_str!("../catalog.json");

pub fn remote_url() -> String {
    format!("https://raw.githubusercontent.com/{ORG}/{MANAGER_REPO}/main/catalog.json")
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CatalogFile {
    #[serde(default)]
    pub synths: Vec<CatalogEntry>,
    /// Repositories that are not synths.
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub repo: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// A path in the repository, or a full URL.
    #[serde(default)]
    pub screenshot: Option<String>,
    /// The plugins' bundle names without extension, used to notice copies installed by hand.
    #[serde(default)]
    pub plugins: Vec<String>,
    /// Bundle names from before the synth was renamed, without extension. Installing it
    /// removes those copies, which hosts would list as the same plugin.
    #[serde(default)]
    pub formerly: Vec<String>,
    /// Where to get the OS or firmware the synth runs: a section of its README
    /// (`get-the-os`) or a full URL; empty for none. Without it, the README is searched
    /// for a heading on getting the OS or firmware.
    #[serde(default)]
    pub os: Option<String>,
    /// An instrument (`synth`, the default) or an effect (`fx`), listed in its own section.
    #[serde(default)]
    pub kind: Kind,
}

/// What a plugin is, for the list's sections.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Synth,
    Fx,
}

impl Kind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Synth => "SYNTHS",
            Self::Fx => "FX",
        }
    }
}

pub fn embedded() -> CatalogFile {
    serde_json::from_str(EMBEDDED).expect("catalog.json is valid")
}

/// A synth as the manager lists it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Synth {
    pub repo: String,
    pub name: String,
    pub description: String,
    pub screenshot_url: Option<String>,
    pub plugins: Vec<String>,
    /// The plugins' bundle names before the synth was renamed.
    #[serde(default)]
    pub formerly: Vec<String>,
    #[serde(default)]
    pub kind: Kind,
    pub html_url: String,
    /// The page that explains how to get the synth's OS, when it needs one.
    #[serde(default)]
    pub os_url: Option<String>,
    /// The highest stable release with a download for this system, if any.
    pub release: Option<Release>,
    /// The highest pre-release with a download for this system, when it is newer than
    /// `release`. Offered to those who follow the synth's pre-releases.
    #[serde(default)]
    pub pre_release: Option<Release>,
    /// Release notes, highest version first.
    #[serde(default)]
    pub changelog: Vec<crate::changelog::Note>,
    /// Every version with a download for this system, highest first, pre-releases
    /// included: what the changelog offers to install.
    #[serde(default)]
    pub versions: Vec<Release>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Release {
    pub tag: String,
    pub prerelease: bool,
    pub html_url: String,
    pub asset: Asset,
    /// A `SHA256SUMS` file published with the release, checked when present.
    pub checksums: Option<Asset>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

impl Synth {
    /// The folder under the shared data root that holds this synth's extra files.
    pub fn data_folder(&self) -> String {
        self.name
            .chars()
            .map(|c| if r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_are_marked_and_synths_are_the_default() {
        let f: CatalogFile = serde_json::from_str(
            r#"{"synths": [{"repo": "a", "name": "a"}, {"repo": "b", "name": "b", "kind": "fx"}]}"#,
        )
        .unwrap();
        assert_eq!(f.synths[0].kind, Kind::Synth);
        assert_eq!(f.synths[1].kind, Kind::Fx);
        assert!(embedded().synths.iter().any(|e| e.kind == Kind::Fx));
    }

    #[test]
    fn the_embedded_catalog_reads() {
        let c = embedded();
        assert!(c.synths.iter().any(|s| s.repo == "bluebox"));
        assert!(c.exclude.iter().any(|r| r == MANAGER_REPO));
        for s in &c.synths {
            assert!(!s.plugins.is_empty(), "{} names its plugins", s.repo);
            assert!(s.description.is_some() && s.screenshot.is_some());
        }
    }
}
