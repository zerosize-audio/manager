//! Downloading a release archive, unpacking it and putting its plugins in place.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::catalog::{Release, Synth};
use crate::http::Client;
use crate::platform::{self, Format, Platform};
use crate::privileged::{self, Elevate, Op};
use crate::state::{self, Record, Targets};

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Queued,
    Downloading {
        done: u64,
        total: u64,
    },
    Verifying,
    Installing,
    /// The system's permission prompt is open.
    Permission,
    Removing,
}

pub type Result<T> = std::result::Result<T, String>;

fn io<E: std::fmt::Display>(what: &str, path: &Path) -> impl FnOnce(E) -> String {
    let p = platform::shown(path);
    move |e| format!("{what} {p}: {e}")
}

/// Downloads `release` for `synth` and installs it over `prev`.
pub fn install(
    client: &Client,
    synth: &Synth,
    release: &Release,
    prev: Option<&Record>,
    targets: &Targets,
    cache: &Path,
    progress: &mut dyn FnMut(Phase),
    elevate: Elevate,
) -> Result<Record> {
    let downloads = cache.join("downloads");
    let archive = downloads.join(&release.asset.name);
    let _ = std::fs::remove_file(&archive);
    client
        .download(&release.asset.url, &archive, &mut |done, total| {
            progress(Phase::Downloading { done, total });
        })
        .map_err(|e| format!("download failed: {e}"))?;

    progress(Phase::Verifying);
    if let Some(sums) = &release.checksums {
        let text = client
            .text(&sums.url)
            .map_err(|e| format!("could not read the checksums: {e}"))?;
        verify_sha256(&archive, &text, &release.asset.name)?;
    }

    progress(Phase::Installing);
    let staging = cache.join("staging").join(&synth.repo);
    let _ = std::fs::remove_dir_all(&staging);
    let former = former_copies(&synth.formerly, targets, |f| {
        state::plugin_dirs(f, Platform::current().os, targets)
    });
    let prev = with_former_copies(prev, former);
    let result = extract(&archive, &staging).and_then(|()| {
        place(
            &content_root(&staging),
            &synth.data_folder(),
            &release.tag,
            prev.as_ref(),
            targets,
            elevate,
        )
    });
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_file(&archive);
    result
}

/// Plugins still there under a synth's former names, in the formats being installed: put
/// there by hand, they are in no record.
fn former_copies(
    names: &[String],
    targets: &Targets,
    dirs: impl Fn(Format) -> Vec<PathBuf>,
) -> Vec<PathBuf> {
    let mut found = BTreeSet::new();
    for &format in targets.plugin_dirs.keys() {
        for dir in dirs(format) {
            for name in names {
                let copy = dir.join(format!("{name}.{}", format.ext()));
                if copy.exists() {
                    found.insert(copy);
                }
            }
        }
    }
    found.into_iter().collect()
}

/// `prev` with `former` among its plugins, so that [`place`] removes them with the rest of
/// what the new version replaces.
fn with_former_copies(prev: Option<&Record>, former: Vec<PathBuf>) -> Option<Record> {
    if prev.is_none() && former.is_empty() {
        return None;
    }
    let mut record = prev.cloned().unwrap_or_default();
    for copy in former {
        if !record.plugins.contains(&copy) {
            record.plugins.push(copy);
        }
    }
    Some(record)
}

/// Checks `file` against its line in a `sha256sum`-style list. A list that does not name
/// the file is an error: it was published to cover every archive.
pub fn verify_sha256(file: &Path, sums: &str, name: &str) -> Result<()> {
    let expected = sums
        .lines()
        .find_map(|l| {
            let (hash, rest) = l.trim().split_once(char::is_whitespace)?;
            let file = rest.trim_start().trim_start_matches('*');
            (file == name).then(|| hash.to_ascii_lowercase())
        })
        .ok_or_else(|| format!("the release's checksums do not list {name}"))?;
    let mut f = std::fs::File::open(file).map_err(io("cannot open", file))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 256 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(io("cannot read", file))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let got: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if got == expected {
        Ok(())
    } else {
        Err(format!("{name} is damaged: its checksum does not match"))
    }
}

/// Unpacks a `.zip`, `.tar.gz` or `.tgz` into `dest`. Entries that would land outside
/// `dest` are refused by both readers.
pub fn extract(archive: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest).map_err(io("cannot create", dest))?;
    let name = archive
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let file = std::fs::File::open(archive).map_err(io("cannot open", archive))?;
    if name.ends_with(".zip") {
        zip::ZipArchive::new(file)
            .and_then(|mut z| z.extract(dest))
            .map_err(|e| format!("cannot unpack {name}: {e}"))
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
        tar.set_preserve_permissions(true);
        tar.unpack(dest)
            .map_err(|e| format!("cannot unpack {name}: {e}"))
    } else {
        Err(format!("{name} is not an archive the manager can open"))
    }
}

/// Archives usually hold one folder (`VXT-Emulator-v0.2.4-Linux/`); that folder, if so.
pub fn content_root(dir: &Path) -> PathBuf {
    let entries: Vec<_> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    let n = e.file_name();
                    n != "__MACOSX" && n != ".DS_Store"
                })
                .collect()
        })
        .unwrap_or_default();
    match entries.as_slice() {
        [only]
            if only.path().is_dir()
                && Format::of(&only.file_name().to_string_lossy()).is_none() =>
        {
            only.path()
        }
        _ => dir.to_owned(),
    }
}

/// The plugin bundles under `root` (not looking inside a bundle: a Windows VST3 bundle
/// holds a `.vst3` file of its own), and the top-level entries that are something else.
pub fn find_bundles(root: &Path) -> (Vec<(Format, PathBuf)>, Vec<PathBuf>) {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<(Format, PathBuf)>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            if let Some(f) = Format::of(&name) {
                out.push((f, p));
            } else if p.is_dir() && depth < 4 && !p.is_symlink() {
                walk(&p, depth + 1, out);
            }
        }
    }
    let mut bundles = Vec::new();
    walk(root, 0, &mut bundles);
    let mut extras: Vec<PathBuf> = std::fs::read_dir(root)
        .map(|rd| rd.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    extras.retain(|p| {
        let n = p.file_name().unwrap_or_default();
        n != "__MACOSX" && n != ".DS_Store" && !bundles.iter().any(|(_, b)| b.starts_with(p))
    });
    extras.sort();
    (bundles, extras)
}

/// Copies a file, folder or symlink; calls `seen` with each file's path relative to `src`.
fn copy_tree(
    src: &Path,
    dst: &Path,
    rel: &Path,
    seen: &mut dyn FnMut(&Path),
) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(src)?;
    if meta.is_symlink() {
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(dst);
            std::os::unix::fs::symlink(std::fs::read_link(src)?, dst)?;
            seen(rel);
            return Ok(());
        }
    }
    if meta.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            copy_tree(
                &e.path(),
                &dst.join(e.file_name()),
                &rel.join(e.file_name()),
                seen,
            )?;
        }
    } else {
        if dst.is_dir() {
            std::fs::remove_dir_all(dst)?;
        }
        std::fs::copy(src, dst)?;
        seen(rel);
    }
    Ok(())
}

/// Puts an unpacked release in place: each plugin bundle replaces any older copy in its
/// format's folder, and every other top-level file goes to the synth's data folder.
pub fn place(
    root: &Path,
    folder: &str,
    tag: &str,
    prev: Option<&Record>,
    targets: &Targets,
    elevate: Elevate,
) -> Result<Record> {
    let (bundles, extras) = find_bundles(root);
    let mut ops = Vec::new();
    let mut plugins = Vec::new();
    for (format, src) in &bundles {
        let Some(dir) = targets.plugin_dirs.get(format) else {
            continue;
        };
        let dest = dir.join(src.file_name().unwrap_or_default());
        ops.push(Op::Replace {
            src: src.clone(),
            dest: dest.clone(),
        });
        plugins.push(dest);
    }
    if plugins.is_empty() {
        let found = if bundles.is_empty() {
            "no plugins".to_owned()
        } else {
            "no plugins in the formats you chose".to_owned()
        };
        return Err(format!("the release holds {found}"));
    }
    privileged::apply(&ops, &mut *elevate)?;
    // Then the previous version's plugins this one does not replace (another format, or
    // the other of this user / all users): only once the new ones are in, so a refused
    // permission prompt doesn't leave the synth with neither.
    if let Some(prev) = prev {
        let stale: Vec<Op> = prev
            .plugins
            .iter()
            .filter(|p| !plugins.contains(p))
            .map(|p| Op::Remove(p.clone()))
            .collect();
        privileged::apply(&stale, elevate)?;
    }

    let mut data_dir = None;
    let mut data_files = Vec::new();
    if !extras.is_empty() {
        let dir = targets.data_root.join(folder);
        std::fs::create_dir_all(&dir).map_err(io("cannot create", &dir))?;
        for src in &extras {
            let name = PathBuf::from(src.file_name().unwrap_or_default());
            copy_tree(src, &dir.join(&name), &name, &mut |rel| {
                data_files.push(rel.to_owned());
            })
            .map_err(io("cannot copy to", &dir))?;
        }
        data_files.sort();
        data_dir = Some(dir);
    }

    // The previous version's extra files that this one does not have.
    if let Some(prev) = prev
        && let Some(old_dir) = &prev.data_dir
    {
        let keep: BTreeSet<&PathBuf> = data_files.iter().collect();
        let stale: Vec<PathBuf> = prev
            .data_files
            .iter()
            .filter(|f| data_dir.as_ref() != Some(old_dir) || !keep.contains(f))
            .cloned()
            .collect();
        remove_files(old_dir, &stale);
    }

    // Plugins and standalone apps open without Gatekeeper's warning.
    let mut cleared = plugins.clone();
    if let Some(dir) = &data_dir {
        cleared.push(dir.clone());
    }
    privileged::unquarantine(&cleared);

    Ok(Record {
        tag: tag.to_owned(),
        plugins,
        data_dir,
        data_files,
    })
}

/// Removes `files` (relative to `dir`) and the folders they leave empty; the folder's
/// other contents, such as the user's presets, stay.
fn remove_files(dir: &Path, files: &[PathBuf]) {
    let mut parents = BTreeSet::new();
    for f in files {
        let _ = std::fs::remove_file(dir.join(f));
        let mut p = f.parent();
        while let Some(d) = p.filter(|d| !d.as_os_str().is_empty()) {
            parents.insert(d.to_owned());
            p = d.parent();
        }
    }
    // Deepest first.
    let mut parents: Vec<_> = parents.into_iter().collect();
    parents.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for d in parents {
        let _ = std::fs::remove_dir(dir.join(d));
    }
    let _ = std::fs::remove_dir(dir);
}

/// What [`relocate`] does: copies to make, then the old copies to remove, and the
/// records as they will be.
pub struct Relocation {
    copies: Vec<Op>,
    removals: Vec<Op>,
    pub moved: Vec<(String, Record)>,
}

/// Plans moving installed plugins that are not where `targets` puts their format now.
/// Plugins of a format no longer installed, and ones deleted by hand, stay as they are.
pub fn relocation(records: &[(String, Record)], targets: &Targets) -> Relocation {
    let mut plan = Relocation {
        copies: Vec::new(),
        removals: Vec::new(),
        moved: Vec::new(),
    };
    for (repo, record) in records {
        let mut new = record.clone();
        for p in &mut new.plugins {
            let Some(name) = p.file_name().map(ToOwned::to_owned) else {
                continue;
            };
            let Some(dir) =
                Format::of(&name.to_string_lossy()).and_then(|f| targets.plugin_dirs.get(&f))
            else {
                continue;
            };
            if p.parent() == Some(dir.as_path()) || !p.exists() {
                continue;
            }
            let dest = dir.join(name);
            plan.copies.push(Op::Replace {
                src: p.clone(),
                dest: dest.clone(),
            });
            plan.removals.push(Op::Remove(p.clone()));
            *p = dest;
        }
        if new != *record {
            plan.moved.push((repo.clone(), new));
        }
    }
    plan
}

/// Moves installed plugins to where `targets` puts their format now, every synth in one
/// batch (one permission prompt at most). Returns the records that changed.
pub fn relocate(
    records: &[(String, Record)],
    targets: &Targets,
    elevate: Elevate,
) -> Result<Vec<(String, Record)>> {
    let plan = relocation(records, targets);
    // Copies first, in their own batch: the old plugins go only once the new ones are
    // in place, so a refused permission prompt loses nothing.
    privileged::apply(&plan.copies, &mut *elevate)?;
    privileged::apply(&plan.removals, elevate)?;
    Ok(plan.moved)
}

/// Uninstalls what `record` lists.
pub fn remove(record: &Record, elevate: Elevate) -> Result<()> {
    let ops: Vec<Op> = record
        .plugins
        .iter()
        .map(|p| Op::Remove(p.clone()))
        .collect();
    privileged::apply(&ops, elevate)?;
    if let Some(dir) = &record.data_dir {
        remove_files(dir, &record.data_files);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::io::Write;

    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    /// These tests write only to temporary folders: nothing should need permission.
    fn no_elevation(ops: &[Op]) -> Result<()> {
        panic!("asked for permission for {ops:?}")
    }

    fn targets(base: &Path, formats: &[Format]) -> Targets {
        Targets {
            plugin_dirs: formats
                .iter()
                .map(|f| (*f, base.join(f.ext())))
                .collect::<BTreeMap<_, _>>(),
            data_root: base.join("data"),
        }
    }

    #[test]
    fn relocation_moves_plugins_to_the_new_folders() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("user");
        let vst3 = old.join("vst3/ZS-16.vst3/Contents/x86_64-win/ZS-16.vst3");
        write(&vst3, "vst3");
        write(&old.join("clap/ZS-16.clap"), "clap");
        let record = Record {
            tag: "v0.1.2".into(),
            plugins: vec![
                old.join("vst3/ZS-16.vst3"),
                old.join("clap/ZS-16.clap"),
                // Deleted by hand: left alone.
                old.join("clap/Gone.clap"),
            ],
            ..Record::default()
        };
        let new = dir.path().join("system");
        // CLAP no longer installed: its plugin stays.
        let t = targets(&new, &[Format::Vst3]);
        let records = [("zs-16".to_owned(), record)];
        let moved = relocate(&records, &t, &mut no_elevation).unwrap();
        assert_eq!(moved.len(), 1);
        assert_eq!(
            moved[0].1.plugins,
            [
                new.join("vst3/ZS-16.vst3"),
                old.join("clap/ZS-16.clap"),
                old.join("clap/Gone.clap"),
            ]
        );
        assert!(
            new.join("vst3/ZS-16.vst3/Contents/x86_64-win/ZS-16.vst3")
                .exists()
        );
        assert!(!old.join("vst3/ZS-16.vst3").exists());
        assert!(old.join("clap/ZS-16.clap").exists());
        // Already in place: nothing to do.
        assert_eq!(
            relocation(&[("zs-16".to_owned(), moved[0].1.clone())], &t).moved,
            Vec::new()
        );
    }

    #[test]
    fn a_refused_copy_keeps_the_old_plugins() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("user/clap/ZS-16.clap");
        write(&old, "clap");
        let record = Record {
            tag: "v0.1.2".into(),
            plugins: vec![old.clone()],
            ..Record::default()
        };
        // A folder that cannot be made: a file stands where it would go.
        let blocker = dir.path().join("system");
        write(&blocker, "file");
        let t = targets(&blocker, &[Format::Clap]);
        let records = [("zs-16".to_owned(), record)];
        assert!(relocate(&records, &t, &mut no_elevation).is_err());
        assert!(old.exists());
    }

    /// The layout of `ZS-16-0.1.2-windows-x86_64.zip`.
    fn zs16_windows(root: &Path, marker: &str) {
        write(&root.join("ZS-16.clap"), marker);
        write(
            &root.join("ZS-16.vst3/Contents/x86_64-win/ZS-16.vst3"),
            marker,
        );
        write(&root.join("tbd16-standalone.exe"), marker);
        write(&root.join("sample-rom.tbd"), marker);
        write(&root.join("sdcard_image/factory/kits/a4_dub.json"), marker);
        write(&root.join("README.md"), marker);
    }

    #[test]
    fn finds_bundles_without_looking_inside_them() {
        let dir = tempfile::tempdir().unwrap();
        zs16_windows(dir.path(), "1");
        let (bundles, extras) = find_bundles(dir.path());
        let names: Vec<_> = bundles
            .iter()
            .map(|(f, p)| (*f, p.file_name().unwrap().to_string_lossy().into_owned()))
            .collect();
        assert_eq!(
            names,
            [
                (Format::Clap, "ZS-16.clap".into()),
                (Format::Vst3, "ZS-16.vst3".into())
            ]
        );
        let extras: Vec<_> = extras
            .iter()
            .map(|p| p.file_name().unwrap().to_owned())
            .collect();
        assert_eq!(
            extras,
            [
                "README.md",
                "sample-rom.tbd",
                "sdcard_image",
                "tbd16-standalone.exe"
            ]
        );
    }

    #[test]
    fn installs_updates_and_removes_keeping_user_files() {
        let base = tempfile::tempdir().unwrap();
        let t = targets(base.path(), &[Format::Vst3, Format::Clap]);

        let v1 = base.path().join("v1");
        zs16_windows(&v1, "one");
        write(&v1.join("old-only.txt"), "one");
        let r1 = place(&v1, "ZS-16", "v0.1.1", None, &t, &mut no_elevation).unwrap();
        let clap = base.path().join("clap/ZS-16.clap");
        let vst3 = base
            .path()
            .join("vst3/ZS-16.vst3/Contents/x86_64-win/ZS-16.vst3");
        let data = base.path().join("data/ZS-16");
        assert_eq!(std::fs::read_to_string(&clap).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&vst3).unwrap(), "one");
        assert!(data.join("sdcard_image/factory/kits/a4_dub.json").exists());
        assert!(r1.data_files.contains(&PathBuf::from("old-only.txt")));

        // The user saves a preset next to the factory library.
        write(&data.join("user/my-kit.json"), "mine");
        write(&data.join("sdcard_image/factory/kits/mine.json"), "mine");

        let v2 = base.path().join("v2");
        zs16_windows(&v2, "two");
        let r2 = place(&v2, "ZS-16", "v0.1.2", Some(&r1), &t, &mut no_elevation).unwrap();
        assert_eq!(r2.tag, "v0.1.2");
        assert_eq!(std::fs::read_to_string(&clap).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(&vst3).unwrap(), "two");
        assert!(
            !data.join("old-only.txt").exists(),
            "files the new version dropped go"
        );
        assert!(!base.path().join("clap/ZS-16.clap.zsm-new").exists());

        remove(&r2, &mut no_elevation).unwrap();
        assert!(!clap.exists() && !base.path().join("vst3/ZS-16.vst3").exists());
        assert!(!data.join("sdcard_image/factory/kits/a4_dub.json").exists());
        assert_eq!(
            std::fs::read_to_string(data.join("user/my-kit.json")).unwrap(),
            "mine"
        );
        assert!(data.join("sdcard_image/factory/kits/mine.json").exists());
    }

    /// Installs a release holding `heliosyn` where `sunbox` was, with `prev` as its record.
    fn rename_over(base: &Path, prev: Option<&Record>) -> Record {
        let t = targets(base, &[Format::Vst3, Format::Clap]);
        let src = base.join("src");
        write(&src.join("heliosyn.clap"), "new");
        write(&src.join("heliosyn.vst3/Contents/heliosyn"), "new");
        let former = former_copies(&["sunbox".to_owned()], &t, |f| {
            vec![t.plugin_dirs[&f].clone()]
        });
        let prev = with_former_copies(prev, former);
        let r = place(&src, "heliosyn", "v2", prev.as_ref(), &t, &mut no_elevation).unwrap();
        assert!(base.join("clap/heliosyn.clap").exists());
        assert!(base.join("vst3/heliosyn.vst3").exists());
        assert!(!base.join("clap/sunbox.clap").exists());
        assert!(!base.join("vst3/sunbox.vst3").exists());
        assert_eq!(r.plugins.len(), 2, "the record names the new plugins only");
        r
    }

    #[test]
    fn a_renamed_synth_replaces_its_former_plugins() {
        let base = tempfile::tempdir().unwrap();
        let clap = base.path().join("clap/sunbox.clap");
        let vst3 = base.path().join("vst3/sunbox.vst3");
        let other = base.path().join("clap/other.clap");
        write(&other, "x");

        // Installed by the manager.
        write(&clap, "old");
        write(&vst3.join("Contents/sunbox"), "old");
        let record = Record {
            tag: "v1".into(),
            plugins: vec![clap.clone(), vst3.clone()],
            ..Record::default()
        };
        rename_over(base.path(), Some(&record));

        // Put there by hand.
        write(&clap, "old");
        write(&vst3.join("Contents/sunbox"), "old");
        rename_over(base.path(), None);
        assert!(other.exists());
    }

    #[test]
    fn a_former_copy_stays_in_a_format_not_installed() {
        let base = tempfile::tempdir().unwrap();
        write(&base.path().join("clap/sunbox.clap"), "old");
        let t = targets(base.path(), &[Format::Vst3]);
        let dirs = |f: Format| vec![base.path().join(f.ext())];
        assert_eq!(
            former_copies(&["sunbox".to_owned()], &t, dirs),
            Vec::<PathBuf>::new()
        );
    }

    #[test]
    fn installs_only_the_chosen_formats() {
        let base = tempfile::tempdir().unwrap();
        let src = base.path().join("src");
        write(&src.join("digicore.clap"), "x");
        write(
            &src.join("digicore.vst3/Contents/x86_64-linux/digicore.so"),
            "x",
        );
        let r = place(
            &src,
            "digicore",
            "v1",
            None,
            &targets(base.path(), &[Format::Clap]),
            &mut no_elevation,
        )
        .unwrap();
        assert_eq!(r.plugins, [base.path().join("clap/digicore.clap")]);
        assert!(!base.path().join("vst3").exists());

        let none = place(
            &src,
            "digicore",
            "v1",
            None,
            &targets(base.path(), &[Format::Au]),
            &mut no_elevation,
        );
        assert!(none.unwrap_err().contains("formats you chose"));
    }

    #[test]
    fn unpacks_zip_and_tar_gz_into_one_root() {
        let base = tempfile::tempdir().unwrap();
        // zip
        let zpath = base.path().join("VXT-Emulator-v0.2.4-Linux.zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zpath).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("VXT-Emulator-v0.2.4-Linux/VXT Emulator.clap", o)
                .unwrap();
            z.write_all(b"clap").unwrap();
            z.start_file(
                "VXT-Emulator-v0.2.4-Linux/VXT Emulator.vst3/Contents/x86_64-linux/VXT Emulator.so",
                o,
            )
            .unwrap();
            z.write_all(b"so").unwrap();
            z.finish().unwrap();
        }
        let out = base.path().join("z");
        extract(&zpath, &out).unwrap();
        let root = content_root(&out);
        assert!(root.ends_with("VXT-Emulator-v0.2.4-Linux"));
        assert_eq!(find_bundles(&root).0.len(), 2);

        // tar.gz
        let tpath = base.path().join("ZS-16-0.1.2-linux-x86_64.tar.gz");
        {
            let gz = flate2::write::GzEncoder::new(
                std::fs::File::create(&tpath).unwrap(),
                flate2::Compression::fast(),
            );
            let mut tb = tar::Builder::new(gz);
            let mut h = tar::Header::new_gnu();
            h.set_size(4);
            h.set_mode(0o755);
            h.set_cksum();
            tb.append_data(
                &mut h,
                "ZS-16-0.1.2-linux-x86_64/tbd16-standalone",
                &b"elf!"[..],
            )
            .unwrap();
            let mut h = tar::Header::new_gnu();
            h.set_size(4);
            h.set_mode(0o644);
            h.set_cksum();
            tb.append_data(&mut h, "ZS-16-0.1.2-linux-x86_64/ZS-16.clap", &b"clap"[..])
                .unwrap();
            tb.into_inner().unwrap().finish().unwrap();
        }
        let out = base.path().join("t");
        extract(&tpath, &out).unwrap();
        let root = content_root(&out);
        assert!(root.ends_with("ZS-16-0.1.2-linux-x86_64"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(root.join("tbd16-standalone"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o111, 0o111, "the standalone stays executable");
        }
    }

    #[test]
    fn checks_sha256_sums() {
        let base = tempfile::tempdir().unwrap();
        let f = base.path().join("a.zip");
        std::fs::write(&f, b"hello").unwrap();
        let good = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824  a.zip\n\
                    0000000000000000000000000000000000000000000000000000000000000000 *b.zip\n";
        verify_sha256(&f, good, "a.zip").unwrap();
        assert!(
            verify_sha256(&f, good, "b.zip")
                .unwrap_err()
                .contains("damaged")
        );
        assert!(
            verify_sha256(&f, good, "c.zip")
                .unwrap_err()
                .contains("do not list")
        );
    }
}
