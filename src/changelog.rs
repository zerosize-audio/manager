//! Each synth's changelog, from its GitHub release notes: no extra requests, since the
//! release list the manager reads already carries them.

use serde::{Deserialize, Serialize};

use crate::github::GhRelease;
use crate::version;

/// One release's notes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub tag: String,
    /// `18 DEC 2026`, or empty when GitHub gives no date.
    pub date: String,
    pub prerelease: bool,
    pub blocks: Vec<Block>,
}

/// The Markdown the notes use, simplified for drawing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Block {
    Heading(String),
    Bullet(String),
    Text(String),
}

/// The notes of `releases` (drafts left out, pre-releases unless asked), highest version
/// first, as the manager ranks versions.
pub fn notes(releases: &[GhRelease], prereleases: bool) -> Vec<Note> {
    let mut rs: Vec<&GhRelease> = releases
        .iter()
        .filter(|r| !r.draft && (prereleases || !r.prerelease))
        .collect();
    // Stable: tags that are not versions keep GitHub's order, after those that are.
    rs.sort_by_key(|r| std::cmp::Reverse(version::parse(&r.tag_name)));
    rs.into_iter()
        .map(|r| Note {
            tag: r.tag_name.clone(),
            date: r.published_at.as_deref().map(date).unwrap_or_default(),
            prerelease: r.prerelease,
            blocks: parse(r.body.as_deref().unwrap_or("")),
        })
        .collect()
}

/// `2026-12-18T07:09:00Z` as `18 DEC 2026`.
pub fn date(iso: &str) -> String {
    const MONTHS: [&str; 12] = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let mut parts = iso.get(..10).unwrap_or("").split('-');
    let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next()) else {
        return String::new();
    };
    match (m.parse::<usize>(), d.parse::<u32>()) {
        (Ok(m @ 1..=12), Ok(d)) => format!("{d} {} {y}", MONTHS[m - 1]),
        _ => String::new(),
    }
}

/// Inline Markdown as plain text: links keep their text, emphasis and code marks go.
fn inline(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        if let Some(j) = after.find("](")
            && let Some(k) = after[j + 2..].find(')')
        {
            out.push_str(&after[..j]);
            rest = &after[j + 2 + k + 1..];
        } else {
            out.push('[');
            rest = after;
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace("__", "").replace('`', "")
}

/// Splits release notes into headings, bullets and paragraphs. When the notes have
/// headings, whatever comes before the first one (a fixed introduction, as on VXT's
/// releases) is left out.
pub fn parse(md: &str) -> Vec<Block> {
    let lines: Vec<&str> = md.lines().collect();
    let first_heading = lines.iter().position(|l| l.trim_start().starts_with('#'));
    let mut blocks: Vec<Block> = Vec::new();
    // Whether the next line may continue the last block.
    let mut open = false;
    for line in &lines[first_heading.unwrap_or(0)..] {
        let t = line.trim();
        if t.is_empty() {
            open = false;
            continue;
        }
        if t.starts_with('#') {
            blocks.push(Block::Heading(inline(t.trim_start_matches('#').trim())));
            open = false;
        } else if let Some(b) = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| t.strip_prefix("+ "))
        {
            blocks.push(Block::Bullet(inline(b)));
            open = true;
        } else if open && let Some(Block::Bullet(s) | Block::Text(s)) = blocks.last_mut() {
            s.push(' ');
            s.push_str(&inline(t));
        } else {
            blocks.push(Block::Text(inline(t)));
            open = true;
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_zs16_style_notes() {
        let md = "### Changed\n\n- The Input track starts at 0 dB gain, as on the hardware, instead of -39 dB.\n- Host defaults of Master Level, FX1 Delay and FX2 Reverb now match the levels\n  a new instance actually plays.\n\n### Fixed\n\n- Reloading a project restores every **track's** sound;\n  see [issue 4](https://example.com/4) and `keymap.json`.\n";
        assert_eq!(
            parse(md),
            [
                Block::Heading("Changed".into()),
                Block::Bullet("The Input track starts at 0 dB gain, as on the hardware, instead of -39 dB.".into()),
                Block::Bullet("Host defaults of Master Level, FX1 Delay and FX2 Reverb now match the levels a new instance actually plays.".into()),
                Block::Heading("Fixed".into()),
                Block::Bullet("Reloading a project restores every track's sound; see issue 4 and keymap.json.".into()),
            ]
        );
    }

    #[test]
    fn skips_the_introduction_before_the_first_heading() {
        let md = "VXT Emulator runs your own V-Synth XT OS package.\nSetup and details: https://github.com/zerosize-audio/vxt#readme\n\n### Fixed\n\n- On Windows the JIT's threads run at normal priority again.";
        assert_eq!(
            parse(md),
            [
                Block::Heading("Fixed".into()),
                Block::Bullet("On Windows the JIT's threads run at normal priority again.".into()),
            ]
        );
        // Without headings, everything is kept.
        assert_eq!(
            parse("First public preview.\nMore to come."),
            [Block::Text("First public preview. More to come.".into())]
        );
        assert_eq!(parse(""), Vec::<Block>::new());
    }

    #[test]
    fn dates_and_order() {
        assert_eq!(date("2026-12-18T07:09:00Z"), "18 DEC 2026");
        assert_eq!(date("2026-01-05"), "5 JAN 2026");
        assert_eq!(date("soon"), "");
        let rel = |tag: &str, pre: bool| GhRelease {
            tag_name: tag.into(),
            draft: false,
            prerelease: pre,
            html_url: String::new(),
            assets: vec![],
            body: Some(format!("### New\n- {tag}")),
            published_at: Some("2026-12-01T00:00:00Z".into()),
        };
        let rs = [
            rel("v0.1.11", false),
            rel("v0.3.0-beta.1", true),
            rel("v0.2.0", false),
        ];
        let tags = |n: Vec<Note>| n.into_iter().map(|n| n.tag).collect::<Vec<_>>();
        assert_eq!(tags(notes(&rs, false)), ["v0.2.0", "v0.1.11"]);
        assert_eq!(
            tags(notes(&rs, true)),
            ["v0.3.0-beta.1", "v0.2.0", "v0.1.11"]
        );
        assert_eq!(notes(&rs, false)[0].date, "1 DEC 2026");
    }
}
