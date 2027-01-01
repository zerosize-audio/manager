//! Reading the organisation's repositories and releases from GitHub.

use serde::Deserialize;

use crate::catalog::{self, Asset, CatalogFile, ORG, Release, Synth};
use crate::http::{Client, Error};
use crate::platform::{Arch, Os, Platform};

#[derive(Clone, Debug, Deserialize)]
pub struct Repo {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "main_branch")]
    pub default_branch: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub fork: bool,
    pub html_url: String,
}

fn main_branch() -> String {
    "main".into()
}

#[derive(Clone, Debug, Deserialize)]
pub struct GhRelease {
    pub tag_name: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<GhAsset>,
    /// The release notes, in Markdown.
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub published_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

impl From<&GhAsset> for Asset {
    fn from(a: &GhAsset) -> Self {
        Self {
            name: a.name.clone(),
            url: a.browser_download_url.clone(),
            size: a.size,
        }
    }
}

pub fn org_repos(client: &Client) -> Result<Vec<Repo>, Error> {
    client.json(&format!(
        "https://api.github.com/orgs/{ORG}/repos?per_page=100&type=public"
    ))
}

pub fn releases(client: &Client, repo: &str) -> Result<Vec<GhRelease>, Error> {
    client.json(&format!(
        "https://api.github.com/repos/{ORG}/{repo}/releases?per_page=30"
    ))
}

/// The catalog from this repository's default branch, or the built-in copy.
pub fn catalog(client: &Client) -> CatalogFile {
    client
        .text(&catalog::remote_url())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(catalog::embedded)
}

const ARCHIVES: [&str; 3] = [".zip", ".tar.gz", ".tgz"];

/// The release archive built for `platform`, by its name: `VXT-Emulator-v0.2.4-macOS.zip`,
/// `ZS-16-0.1.2-linux-x86_64.tar.gz`. Source archives and builds for another processor are
/// left out.
pub fn select_asset(assets: &[GhAsset], platform: Platform) -> Option<&GhAsset> {
    let os_words: &[&str] = match platform.os {
        Os::Linux => &["linux"],
        Os::MacOs => &["macos", "mac", "osx", "darwin", "apple"],
        Os::Windows => &["windows", "win", "win64", "win32"],
    };
    let ours: &[&str] = match platform.arch {
        Arch::X86_64 => &["x86_64", "x86-64", "amd64", "x64"],
        Arch::Aarch64 => &["arm64", "aarch64"],
        Arch::Other => &[],
    };
    let any_arch = [
        "x86_64", "x86-64", "amd64", "x64", "arm64", "aarch64", "i686", "x86",
    ];
    let mut best: Option<(u8, &GhAsset)> = None;
    for a in assets {
        let name = a.name.to_ascii_lowercase();
        if !ARCHIVES.iter().any(|e| name.ends_with(e)) {
            continue;
        }
        let words: Vec<&str> = name
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        if words
            .iter()
            .any(|w| matches!(*w, "src" | "source" | "sources"))
        {
            continue;
        }
        if !words.iter().any(|w| os_words.contains(w)) {
            continue;
        }
        let names_ours = ours.iter().any(|t| name.contains(t));
        let names_other = !names_ours
            && any_arch.iter().any(|t| name.contains(t))
            && !words.contains(&"universal");
        if names_other {
            continue;
        }
        let score = if names_ours || words.contains(&"universal") {
            2
        } else {
            1
        };
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, a));
        }
    }
    best.map(|(_, a)| a)
}

/// The highest-versioned release (stable only, unless `prereleases`) with an archive for
/// `platform`. Versions are read from the tags, so a fix published later for an older line
/// (0.1.11 after 0.2.0) does not count as the latest. Tags that are not versions rank
/// below those that are; among them, GitHub's order (newest first) decides.
pub fn pick_release(
    releases: &[GhRelease],
    platform: Platform,
    prereleases: bool,
) -> Option<Release> {
    let mut best: Option<(Option<semver::Version>, Release)> = None;
    for r in releases
        .iter()
        .filter(|r| !r.draft && (prereleases || !r.prerelease))
    {
        let version = crate::version::parse(&r.tag_name);
        // `None < Some(_)`; the first of equals (the newest) is kept.
        if best.as_ref().is_some_and(|(v, _)| *v >= version) {
            continue;
        }
        if let Some(release) = installable(r, platform) {
            best = Some((version, release));
        }
    }
    best.map(|(_, r)| r)
}

/// `r` as a release the manager can install here: `None` without a download for
/// `platform`.
fn installable(r: &GhRelease, platform: Platform) -> Option<Release> {
    let asset = select_asset(&r.assets, platform)?;
    let checksums = r.assets.iter().find(|a| {
        let n = a.name.to_ascii_lowercase();
        n.starts_with("sha256sums") || n == "checksums.txt"
    });
    Some(Release {
        tag: r.tag_name.clone(),
        prerelease: r.prerelease,
        html_url: r.html_url.clone(),
        asset: asset.into(),
        checksums: checksums.map(Into::into),
    })
}

/// Every release, pre-releases included, that has a download for `platform`, highest
/// version first: what can be installed in place of the latest.
pub fn versions(releases: &[GhRelease], platform: Platform) -> Vec<Release> {
    let mut rs: Vec<&GhRelease> = releases.iter().filter(|r| !r.draft).collect();
    rs.sort_by_key(|r| std::cmp::Reverse(crate::version::parse(&r.tag_name)));
    rs.into_iter()
        .filter_map(|r| installable(r, platform))
        .collect()
}

/// The README section that says how to get the OS or firmware a synth runs, as the
/// anchor GitHub gives its heading: the first heading that names the OS, firmware or a
/// ROM together with getting it ("Get the OS", "Getting the OS files", "Download the
/// firmware"). Headings in code blocks don't count.
pub fn readme_os_section(md: &str) -> Option<String> {
    const WHAT: [&str; 5] = ["os", "firmware", "rom", "roms", "operating"];
    const GET: [&str; 8] = [
        "get",
        "getting",
        "obtain",
        "obtaining",
        "download",
        "downloading",
        "find",
        "where",
    ];
    let mut fenced = false;
    for line in md.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced || !t.starts_with('#') {
            continue;
        }
        let heading = t.trim_start_matches('#');
        if !heading.starts_with(' ') {
            continue;
        }
        let heading = heading.trim().trim_end_matches('#').trim();
        let words: Vec<String> = heading
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect();
        let has = |set: &[&str]| words.iter().any(|w| set.contains(&w.as_str()));
        if has(&WHAT) && has(&GET) {
            return Some(heading_anchor(heading));
        }
    }
    None
}

/// The anchor GitHub gives a heading: lower case, punctuation dropped, spaces as hyphens.
pub fn heading_anchor(heading: &str) -> String {
    heading
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

/// The first picture in a README that is not a badge, as a URL.
pub fn readme_image(md: &str, repo: &str, branch: &str) -> Option<String> {
    let mut found = Vec::new();
    // Markdown images: ![alt](src "title")
    let mut rest = md;
    while let Some(i) = rest.find("![") {
        rest = &rest[i + 2..];
        if let Some(j) = rest.find("](") {
            let tail = &rest[j + 2..];
            if let Some(k) = tail.find(')') {
                let src = tail[..k].split_whitespace().next().unwrap_or("");
                found.push((md.len() - rest.len(), src.to_owned()));
            }
        }
    }
    // HTML images: <img src="...">
    let mut rest = md;
    while let Some(i) = rest.find("<img") {
        rest = &rest[i + 4..];
        let tag_end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..tag_end];
        if let Some(s) = tag.find("src=") {
            let v = &tag[s + 4..];
            let q = v.chars().next().unwrap_or('"');
            let v = v.trim_start_matches(q);
            let src = v.split(q).next().unwrap_or("");
            found.push((md.len() - rest.len(), src.to_owned()));
        }
    }
    found.sort_by_key(|(at, _)| *at);
    found
        .into_iter()
        .map(|(_, s)| s)
        .find(|s| {
            let l = s.to_ascii_lowercase();
            !s.is_empty()
                && !l.contains("badge")
                && !l.contains("shields.io")
                && !l.contains("img.youtube.com")
                && !l.ends_with(".svg")
        })
        .map(|s| resolve_url(&s, repo, branch))
}

/// A repository path as a raw file URL; full URLs pass through.
/// The highest stable release, and the highest pre-release when it is newer than that.
pub fn releases_for(rs: &[GhRelease], platform: Platform) -> (Option<Release>, Option<Release>) {
    let stable = pick_release(rs, platform, false);
    let pre = pick_release(rs, platform, true).filter(|p| {
        p.prerelease
            && stable
                .as_ref()
                .is_none_or(|s| crate::version::is_newer(&p.tag, &s.tag))
    });
    (stable, pre)
}

/// The page for a catalog entry's `os`: a full URL as it is, otherwise a section of the
/// README on the repository's page.
pub fn os_url(os: &str, html_url: &str) -> String {
    if os.starts_with("http://") || os.starts_with("https://") {
        return os.to_owned();
    }
    format!("{html_url}#{}", os.trim_start_matches('#'))
}

pub fn resolve_url(src: &str, repo: &str, branch: &str) -> String {
    if src.starts_with("http://") || src.starts_with("https://") {
        return src.to_owned();
    }
    let path = src.trim_start_matches("./").trim_start_matches('/');
    format!("https://raw.githubusercontent.com/{ORG}/{repo}/{branch}/{path}")
}

/// Everything the synth list shows: the catalog's synths, plus any other repository of
/// the organisation that has a release for this system.
/// Each synth carries both its stable release and any newer pre-release, with notes for
/// both, so following a synth's pre-releases needs no new requests.
pub fn synths(client: &Client, platform: Platform) -> Result<Vec<Synth>, Error> {
    let catalog = catalog(client);
    // Discovery is a bonus: without it the catalog's synths still list.
    let repos = match org_repos(client) {
        Ok(r) => r,
        Err(e @ Error::Network(_)) => return Err(e),
        Err(_) => Vec::new(),
    };
    let mut out = Vec::new();
    for entry in &catalog.synths {
        let repo = repos.iter().find(|r| r.name == entry.repo);
        if repo.is_some_and(|r| r.archived) {
            continue;
        }
        let branch = repo.map_or("main", |r| r.default_branch.as_str());
        let rs = match releases(client, &entry.repo) {
            Ok(rs) => rs,
            Err(e @ (Error::Network(_) | Error::RateLimited)) => return Err(e),
            Err(_) => Vec::new(),
        };
        let (release, pre_release) = releases_for(&rs, platform);
        // The catalog's own link wins (an empty one means none); otherwise the README
        // is read for a section on getting the OS. Raw files cost no API requests.
        let os = match entry.os.as_deref() {
            Some("") => None,
            Some(o) => Some(o.to_owned()),
            None => client
                .text(&resolve_url("README.md", &entry.repo, branch))
                .ok()
                .and_then(|md| readme_os_section(&md)),
        };
        let html_url = repo.map_or_else(
            || format!("https://github.com/{ORG}/{}", entry.repo),
            |r| r.html_url.clone(),
        );
        out.push(Synth {
            repo: entry.repo.clone(),
            name: entry.name.clone(),
            description: entry
                .description
                .clone()
                .or_else(|| repo.and_then(|r| r.description.clone()))
                .unwrap_or_default(),
            screenshot_url: entry
                .screenshot
                .as_deref()
                .map(|s| resolve_url(s, &entry.repo, branch)),
            plugins: entry.plugins.clone(),
            formerly: entry.formerly.clone(),
            kind: entry.kind,
            html_url: html_url.clone(),
            os_url: os.map(|o| os_url(&o, &html_url)),
            release,
            pre_release,
            changelog: crate::changelog::notes(&rs, true),
            versions: versions(&rs, platform),
        });
    }
    for repo in &repos {
        let known = catalog.synths.iter().any(|e| e.repo == repo.name)
            || catalog.exclude.iter().any(|e| e == &repo.name);
        if known || repo.archived || repo.fork {
            continue;
        }
        let rs = releases(client, &repo.name).unwrap_or_default();
        let (release, pre_release) = releases_for(&rs, platform);
        if release.is_none() && pre_release.is_none() {
            continue;
        }
        let readme = client
            .text(&resolve_url("README.md", &repo.name, &repo.default_branch))
            .ok();
        let screenshot_url = readme
            .as_deref()
            .and_then(|md| readme_image(md, &repo.name, &repo.default_branch));
        let os = readme.as_deref().and_then(readme_os_section);
        out.push(Synth {
            repo: repo.name.clone(),
            name: repo.name.clone(),
            description: repo.description.clone().unwrap_or_default(),
            screenshot_url,
            plugins: vec![repo.name.clone()],
            formerly: Vec::new(),
            kind: crate::catalog::Kind::Synth,
            os_url: os.map(|o| os_url(&o, &repo.html_url)),
            html_url: repo.html_url.clone(),
            release,
            pre_release,
            changelog: crate::changelog::notes(&rs, true),
            versions: versions(&rs, platform),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets(names: &[&str]) -> Vec<GhAsset> {
        names
            .iter()
            .map(|n| GhAsset {
                name: (*n).into(),
                browser_download_url: format!("https://example.com/{n}"),
                size: 1,
            })
            .collect()
    }

    const LINUX: Platform = Platform {
        os: Os::Linux,
        arch: Arch::X86_64,
    };
    const MAC: Platform = Platform {
        os: Os::MacOs,
        arch: Arch::Aarch64,
    };
    const WIN: Platform = Platform {
        os: Os::Windows,
        arch: Arch::X86_64,
    };

    #[test]
    fn picks_each_systems_archive_from_real_release_names() {
        let vxt = assets(&[
            "VXT-Emulator-v0.2.4-Linux.zip",
            "VXT-Emulator-v0.2.4-macOS.zip",
            "VXT-Emulator-v0.2.4-Windows.zip",
        ]);
        assert_eq!(
            select_asset(&vxt, LINUX).unwrap().name,
            "VXT-Emulator-v0.2.4-Linux.zip"
        );
        assert_eq!(
            select_asset(&vxt, MAC).unwrap().name,
            "VXT-Emulator-v0.2.4-macOS.zip"
        );
        assert_eq!(
            select_asset(&vxt, WIN).unwrap().name,
            "VXT-Emulator-v0.2.4-Windows.zip"
        );

        let zs = assets(&[
            "SHA256SUMS.txt",
            "ZS-16-0.1.2-linux-x86_64.tar.gz",
            "ZS-16-0.1.2-macos-arm64.zip",
            "zs-16-0.1.2-src.tar.gz",
            "ZS-16-0.1.2-windows-x86_64.zip",
        ]);
        assert_eq!(
            select_asset(&zs, LINUX).unwrap().name,
            "ZS-16-0.1.2-linux-x86_64.tar.gz"
        );
        assert_eq!(
            select_asset(&zs, MAC).unwrap().name,
            "ZS-16-0.1.2-macos-arm64.zip"
        );
        assert_eq!(
            select_asset(&zs, WIN).unwrap().name,
            "ZS-16-0.1.2-windows-x86_64.zip"
        );
        // No build for an Intel Mac.
        let intel_mac = Platform {
            os: Os::MacOs,
            arch: Arch::X86_64,
        };
        assert!(select_asset(&zs, intel_mac).is_none());
        // "darwin" holds "win" but is not Windows.
        let darwin = assets(&["thing-1.0-darwin.zip"]);
        assert!(select_asset(&darwin, WIN).is_none());
    }

    #[test]
    fn finds_the_os_section_in_a_readme() {
        // The synths' own README headings.
        let vxt = "# VXT Emulator\n## Download\n### By hand\n## Get the OS\n## Two faces\n";
        assert_eq!(readme_os_section(vxt).as_deref(), Some("get-the-os"));
        let bluebox =
            "# Bluebox\n## Install\n## Getting the OS files\n### Loading them into Bluebox\n";
        assert_eq!(
            readme_os_section(bluebox).as_deref(),
            Some("getting-the-os-files")
        );
        let digicore = "# digicore\n## Download\n## Get the hardware\n## What it does\n";
        assert_eq!(readme_os_section(digicore), None);
        let zs16 = "# ZS-16\n## Install\n### Where it finds its assets\n## Building from source\n";
        assert_eq!(readme_os_section(zs16), None);
        // Other wordings, punctuation, and headings in code.
        assert_eq!(
            readme_os_section("## Download the firmware (v1.2)\n").as_deref(),
            Some("download-the-firmware-v12")
        );
        assert_eq!(
            readme_os_section("```\n# get the os\n```\n## Usage\n"),
            None
        );
        assert_eq!(readme_os_section("#Get the OS\n"), None);
        // "macOS" and "iOS" are not the OS.
        assert_eq!(readme_os_section("## Getting it on macOS\n"), None);
    }

    #[test]
    fn os_links_go_to_the_readme_section() {
        let page = "https://github.com/zerosize-audio/vxt";
        assert_eq!(os_url("get-the-os", page), format!("{page}#get-the-os"));
        assert_eq!(os_url("#get-the-os", page), format!("{page}#get-the-os"));
        assert_eq!(
            os_url("https://example.com/os", page),
            "https://example.com/os"
        );
    }

    #[test]
    fn keeps_a_newer_pre_release_beside_the_stable_one() {
        let rel = |tag: &str, pre: bool| GhRelease {
            tag_name: tag.into(),
            draft: false,
            prerelease: pre,
            html_url: String::new(),
            assets: assets(&[&format!("x-{tag}-Linux.zip")]),
            body: None,
            published_at: None,
        };
        let tag = |r: Option<Release>| r.map(|r| r.tag);
        // A beta ahead of the stable release: both.
        let (s, p) = releases_for(&[rel("v0.3.0-beta.1", true), rel("v0.2.4", false)], LINUX);
        assert_eq!(
            (tag(s), tag(p)),
            (Some("v0.2.4".into()), Some("v0.3.0-beta.1".into()))
        );
        // The beta was released as stable: no pre-release to offer.
        let (s, p) = releases_for(&[rel("v0.3.0", false), rel("v0.3.0-beta.1", true)], LINUX);
        assert_eq!((tag(s), tag(p)), (Some("v0.3.0".into()), None));
        // Only pre-releases so far.
        let (s, p) = releases_for(&[rel("v0.1.0-alpha", true)], LINUX);
        assert_eq!((tag(s), tag(p)), (None, Some("v0.1.0-alpha".into())));
    }

    #[test]
    fn lists_every_installable_version_highest_first() {
        let rel = |tag: &str, pre: bool, draft: bool, asset: &str| GhRelease {
            tag_name: tag.into(),
            draft,
            prerelease: pre,
            html_url: String::new(),
            assets: assets(&[asset]),
            body: None,
            published_at: None,
        };
        let rs = [
            rel("v0.1.0", false, false, "x-0.1.0-Linux.zip"),
            rel("v0.3.0-beta.1", true, false, "x-0.3.0-beta.1-Linux.zip"),
            rel("v0.2.0", false, false, "x-0.2.0-Windows.zip"),
            rel("v0.4.0", false, true, "x-0.4.0-Linux.zip"),
            rel("v0.2.4", false, false, "x-0.2.4-Linux.zip"),
        ];
        let tags: Vec<String> = versions(&rs, LINUX).into_iter().map(|r| r.tag).collect();
        // The draft and the release without a Linux download are left out.
        assert_eq!(tags, ["v0.3.0-beta.1", "v0.2.4", "v0.1.0"]);
    }

    #[test]
    fn each_mac_gets_its_own_manager_build() {
        let manager = assets(&[
            "zerosize-manager-0.1.7-Linux-x86_64.zip",
            "zerosize-manager-0.1.7-macOS-arm64.zip",
            "zerosize-manager-0.1.7-macOS-arm64.zip.sha256",
            "zerosize-manager-0.1.7-macOS-x86_64.zip",
            "zerosize-manager-0.1.7-Windows-x86_64.zip",
        ]);
        let intel_mac = Platform {
            os: Os::MacOs,
            arch: Arch::X86_64,
        };
        assert_eq!(
            select_asset(&manager, MAC).unwrap().name,
            "zerosize-manager-0.1.7-macOS-arm64.zip"
        );
        assert_eq!(
            select_asset(&manager, intel_mac).unwrap().name,
            "zerosize-manager-0.1.7-macOS-x86_64.zip"
        );
        // A universal synth build serves both.
        let vxt = assets(&["VXT-Emulator-v0.2.4-macOS.zip"]);
        assert!(select_asset(&vxt, intel_mac).is_some());
    }

    #[test]
    fn skips_prereleases_unless_asked_and_releases_without_a_build() {
        let rel = |tag: &str, pre: bool, names: &[&str]| GhRelease {
            tag_name: tag.into(),
            draft: false,
            prerelease: pre,
            html_url: String::new(),
            assets: assets(names),
            body: None,
            published_at: None,
        };
        let rs = vec![
            rel(
                "v0.1.2",
                true,
                &["ZS-16-0.1.2-linux-x86_64.tar.gz", "SHA256SUMS.txt"],
            ),
            rel("v0.1.1", false, &["ZS-16-0.1.1-windows-x86_64.zip"]),
            rel("v0.1.0", false, &["ZS-16-0.1.0-linux-x86_64.tar.gz"]),
        ];
        assert_eq!(pick_release(&rs, LINUX, false).unwrap().tag, "v0.1.0");
        let pre = pick_release(&rs, LINUX, true).unwrap();
        assert_eq!(pre.tag, "v0.1.2");
        assert_eq!(pre.checksums.unwrap().name, "SHA256SUMS.txt");
        assert!(pick_release(&rs, MAC, true).is_none());
    }

    #[test]
    fn picks_the_highest_version_not_the_newest_release() {
        let rel = |tag: &str| GhRelease {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            html_url: String::new(),
            assets: assets(&[&format!("x-{tag}-Linux.zip")]),
            body: None,
            published_at: None,
        };
        // Newest first, as GitHub lists them: a fix for the 0.1 line after 0.2.0.
        let rs = vec![rel("v0.1.11"), rel("v0.2.0"), rel("v0.1.10")];
        assert_eq!(pick_release(&rs, LINUX, false).unwrap().tag, "v0.2.0");
        // Tags that are not versions lose to those that are...
        let rs = vec![rel("nightly"), rel("v0.1.0")];
        assert_eq!(pick_release(&rs, LINUX, false).unwrap().tag, "v0.1.0");
        // ...and among themselves the newest wins.
        let rs = vec![rel("build-b"), rel("build-a")];
        assert_eq!(pick_release(&rs, LINUX, false).unwrap().tag, "build-b");
    }

    #[test]
    fn finds_the_first_real_picture_in_a_readme() {
        let zs = "# ZS-16\n\n[![CI](https://github.com/x/actions/badge.svg)](y)\n\
                  [![Latest](https://img.shields.io/github/v/release/x)](z)\n\
                  <p align=\"center\">\n  <img src=\"docs/panel.jpg\" width=\"600\" alt=\"panel\">\n</p>\n\
                  ![later](docs/other.png)";
        assert_eq!(
            readme_image(zs, "zs-16", "main").unwrap(),
            "https://raw.githubusercontent.com/zerosize-audio/zs-16/main/docs/panel.jpg"
        );
        let vxt = "# VXT\n\n![The HD editor's HOME page](docs/media/hd-home.png)\n";
        assert!(
            readme_image(vxt, "vxt", "dev")
                .unwrap()
                .ends_with("/vxt/dev/docs/media/hd-home.png")
        );
        assert_eq!(readme_image("no pictures", "a", "main"), None);
    }
}

/// Against the real GitHub: `cargo test -- --ignored live`.
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore = "needs the network"]
    fn live_lists_and_installs() {
        let client = Client::new();
        let platform = Platform {
            os: Os::Linux,
            arch: Arch::X86_64,
        };
        let list = synths(&client, platform).unwrap();
        for s in &list {
            eprintln!(
                "{:10} {:?} {:?}",
                s.repo,
                s.release.as_ref().map(|r| (&r.tag, &r.asset.name)),
                s.screenshot_url
            );
        }
        assert!(list.iter().any(|s| s.repo == "vxt" && s.release.is_some()));
        assert!(list.iter().all(|s| s.repo != "manager"));

        let digicore = list.iter().find(|s| s.repo == "digicore").unwrap();
        let base = tempfile::tempdir().unwrap();
        let targets = crate::state::Targets {
            plugin_dirs: [
                (crate::platform::Format::Vst3, base.path().join("vst3")),
                (crate::platform::Format::Clap, base.path().join("clap")),
            ]
            .into(),
            data_root: base.path().join("data"),
        };
        let rec = crate::install::install(
            &client,
            digicore,
            digicore.release.as_ref().unwrap(),
            None,
            &targets,
            &base.path().join("cache"),
            &mut |_| {},
            &mut |_| Err("no elevation in tests".into()),
        )
        .unwrap();
        eprintln!("{rec:#?}");
        assert!(base.path().join("clap/digicore.clap").is_file());
        assert!(
            base.path()
                .join("vst3/digicore.vst3/Contents/x86_64-linux/digicore.so")
                .is_file()
        );
        assert!(
            base.path()
                .join("data/digicore/digicore-standalone")
                .is_file()
        );
        crate::install::remove(&rec, &mut |_| Err("no elevation in tests".into())).unwrap();
        assert!(!base.path().join("clap/digicore.clap").exists());
    }
}
