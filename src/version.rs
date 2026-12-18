//! Release versions, read from tags such as `v0.2.4`, `0.1` or `v1.2.3-beta.1`.

use semver::Version;

/// The version a tag names, or `None` if it names none.
pub fn parse(tag: &str) -> Option<Version> {
    let t = tag.trim().trim_start_matches(['v', 'V']);
    if let Ok(v) = Version::parse(t) {
        return Some(v);
    }
    // Pad `1` and `1.2` to three parts, keeping any pre-release or build suffix.
    let split = t.find(['-', '+']).unwrap_or(t.len());
    let (core, rest) = t.split_at(split);
    let parts: Vec<&str> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 3 || parts.iter().any(|p| p.parse::<u64>().is_err()) {
        return None;
    }
    let mut padded = parts.join(".");
    for _ in parts.len()..3 {
        padded.push_str(".0");
    }
    Version::parse(&format!("{padded}{rest}")).ok()
}

/// The tag shown to people: the version without a leading `v`.
pub fn display(tag: &str) -> String {
    parse(tag).map_or_else(|| tag.to_owned(), |v| v.to_string())
}

/// True when `latest` is a newer release than `installed`. Tags that are not versions are
/// compared as text: a different tag counts as newer.
pub fn is_newer(latest: &str, installed: &str) -> bool {
    match (parse(latest), parse(installed)) {
        (Some(l), Some(i)) => l > i,
        _ => latest.trim_start_matches('v') != installed.trim_start_matches('v'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tags() {
        assert_eq!(parse("v0.2.4"), Some(Version::new(0, 2, 4)));
        assert_eq!(parse("0.1"), Some(Version::new(0, 1, 0)));
        assert_eq!(parse("V2"), Some(Version::new(2, 0, 0)));
        assert_eq!(parse("v1.2-beta.1").unwrap().to_string(), "1.2.0-beta.1");
        assert_eq!(parse("nightly"), None);
        assert_eq!(display("v0.1.10"), "0.1.10");
    }

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("v0.1.10", "v0.1.9"));
        assert!(is_newer("v0.2.0", "0.1.10"));
        assert!(!is_newer("v0.2.4", "v0.2.4"));
        assert!(!is_newer("v0.2.3", "v0.2.4"));
        assert!(is_newer("v1.0.0", "v1.0.0-rc.1"));
        assert!(is_newer("nightly-2", "nightly-1"));
        assert!(!is_newer("nightly", "nightly"));
    }
}
