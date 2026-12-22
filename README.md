# Zerosize Audio

Installs and updates the [zerosize-audio](https://github.com/zerosize-audio) synths on
macOS, Windows and Linux, and keeps itself up to date.

![The synth list](docs/synths.png)

Each synth shows a screenshot, a description, the latest release and whether it is
installed, up to date or out of date. **INSTALL ALL** installs every synth you don't have
yet; **UPDATE ALL** updates every outdated one. The tabs along the bottom filter the list,
as in Bluebox, whose look the manager borrows (in black on white).

**CHANGELOG** opens a synth's release notes below its card, newest version first. When
the synth is out of date, the versions you don't have yet are marked **NEW** and the one
you have is marked **INSTALLED**; older ones are dimmed. The notes are the GitHub release
notes, so a release with an empty description shows none. Up to eight versions are shown;
the rest are a click away on GitHub.

![A changelog](docs/changelog.png)

| | |
|---|---|
| ![Updates](docs/updates.png) **UPDATES**: what has a newer release | ![Settings](docs/settings.png) **SETTINGS**: formats, folders, pre-releases, self-update |

## Install

Download the zip for your system from the
[latest release](https://github.com/zerosize-audio/manager/releases/latest) and unpack it.
After that, the app keeps itself up to date.

The builds are not signed with a paid Apple or Microsoft certificate, so both systems warn
the first time you open the app. This happens once: updates the app installs itself don't
trigger it again.

**macOS**: `…-macOS-arm64.zip` for Apple silicon, `…-macOS-x86_64.zip` for Intel Macs. Move `Zerosize Audio.app` to Applications and open it. macOS
says it "cannot verify" the app and offers only *Done* or *Move to Trash*: choose *Done*.
Then open **System Settings › Privacy & Security**, scroll to the message about
Zerosize Audio, click **Open Anyway** and confirm with your password. (Right-click › Open
no longer does this since macOS 15.) Or, in Terminal:

```sh
xattr -cr "/Applications/Zerosize Audio.app"
```

**Windows.** Run `zerosize-manager.exe`. If SmartScreen says "Windows protected your PC",
click **More info › Run anyway**.

**Linux.** Run `zerosize-manager`. If your file manager won't start it, make it executable
with `chmod +x zerosize-manager`.

The synth plugins the app installs open in your DAW without these warnings: on macOS it
clears their quarantine flag for you.

## Where things go

The manager downloads each synth's release archive for your system from GitHub, checks it
against the release's `SHA256SUMS` when there is one, and copies its plugins to your
per-user plugin folders, so by default it never needs administrator rights:

| | VST3 | CLAP | AU |
|---|---|---|---|
| macOS | `~/Library/Audio/Plug-Ins/VST3` | `~/Library/Audio/Plug-Ins/CLAP` | `~/Library/Audio/Plug-Ins/Components` |
| Windows | `%LOCALAPPDATA%\Programs\Common\VST3` | `%LOCALAPPDATA%\Programs\Common\CLAP` | |
| Linux | `~/.vst3` | `~/.clap` | |

Everything else in the archive (standalone apps, sound libraries such as ZS-16's
`sdcard_image`) goes to the synth's folder in the shared data folder:
`~/Library/Application Support/zerosize-audio/<Synth>`, `%APPDATA%\zerosize-audio\<Synth>`
or `~/.local/share/zerosize-audio/<Synth>`, which is where the synths look for it.

### Installing for all users

SETTINGS › INSTALL FOR › **ALL USERS** installs plugins to the system folders instead
(`/Library/Audio/Plug-Ins/…`, `C:\Program Files\Common Files\VST3` and `…\CLAP`,
`/usr/lib/vst3` and `/usr/lib/clap`). Each install then asks once, with the system's own
prompt: the administrator password dialog on macOS, UAC on Windows, polkit (`pkexec`) on
Linux. The same prompt appears for THIS USER if a plugin folder exists but isn't yours
(some installers leave `~/Library/Audio/Plug-Ins/Components` owned by an administrator).
Switching between the two moves installed synths on their next install or update.

On macOS the manager clears the quarantine flag (`com.apple.quarantine`) from every
plugin and standalone app it installs, so hosts load them without Gatekeeper's warning.
Windows and Linux have no such flag; elevated installs on Windows also run `Unblock-File`.

An update replaces the plugin bundles and the files the previous version installed.
Removing a synth deletes only what the manager put there: presets you saved in the same
folder stay.

The manager keeps its records in its config folder (`installed.json`, `settings.json`
under `zerosize-audio/manager`). To install a format somewhere else, set it in
`settings.json`:

```json
{ "plugin_dirs": { "Vst3": "C:\\Program Files\\Common Files\\VST3" } }
```

Plugins found in the usual folders that the manager did not install count as
"version unknown" and are offered an update.

## Which synths are listed

[`catalog.json`](catalog.json) names the synths, with their descriptions, screenshots and
plugin names.

A synth that needs an OS or firmware you bring yourself gets a **GET THE OS** button on its
card, opening the section of its README that explains it. The manager finds that section
by itself: the first heading that names the OS, firmware or a ROM together with getting it
(*Get the OS*, *Getting the OS files*, *Download the firmware*). An `os` entry in the
catalog overrides it: a README section (`"os": "get-the-os"`), a full URL, or `""` for no
button. The manager reads it from this repository's `main` branch, so a synth can be
added or reworded without a new manager release. Any other repository of the organisation
with a release for your system is listed too, with its GitHub description and the first
picture in its README. Repositories in `exclude` are not.

Releases are matched to your system by their archive names (`…-Linux.zip`,
`…-macos-arm64.zip`, `…-windows-x86_64.zip`, `.zip` or `.tar.gz`). Pre-releases are left
out unless you ask for them: **PRE-RELEASES** in SETTINGS for every synth, or the
**PRE-RELEASES** button on a synth's card for that synth alone. The button shows while the
synth has a pre-release newer than its latest stable release; turned on, the card offers
that pre-release and its notes join the changelog. Turned off again with a pre-release
installed, the card offers to install the stable release instead.

On an Intel Mac, a synth needs a universal or Intel macOS build (vxt and digicore have universal ones); one built only for Apple silicon, like
ZS-16 today, shows no release there. The latest version is the highest version number
among the tags (`v0.2.0` beats a `v0.1.11` published after it), not the newest release.
The same release list gives the changelog, so it costs no extra requests.

GitHub allows 60 API requests an hour without signing in, about one refresh's worth per
synth. If you hit the limit, the last list is shown; setting `GITHUB_TOKEN` (or
`ZEROSIZE_GITHUB_TOKEN`) lifts it.

## Self-update

At start the manager looks for a newer release of itself. With **AUTO-UPDATE** on (the
default) it downloads and installs it straight away and shows **RESTART FOR x.y.z** in the
header; otherwise it shows the new version and installs it when clicked.

## Building

```sh
cargo run --release
cargo test                    # offline tests
cargo test -- --ignored live  # lists the real releases and installs one into a temp folder
```

On Linux, building needs the X11/Wayland development headers listed in
[`.github/workflows/ci.yml`](.github/workflows/ci.yml).

## Releasing

Bump `version` in `Cargo.toml` (and `Cargo.lock`, which `cargo build` updates) and push
to `main`. When the tests pass and that version has no release yet, CI builds Linux,
Windows and both Macs (Apple silicon and Intel), packages the macOS build as an ad-hoc signed `Zerosize Audio.app`, and
publishes the release, creating the `vX.Y.Z` tag, with `SHA256SUMS.txt`. Pushes to `main`
without a version bump release nothing. On `main` the tests run on Linux and Windows only:
GitHub's macOS runners are often busy, and every commit reaches `main` from a branch where
macOS was already tested. Running managers pick up a new release at their
next start.

The macOS app is ad-hoc signed, not notarized, and the Windows `.exe` is unsigned, so
first launches show the warnings described under [Install](#install).

## Icon

[`packaging/icon/make_icon.py`](packaging/icon/make_icon.py) draws the icon (Pillow) and
writes `assets/icon/`: the window icon, the Windows `.ico` built into the `.exe`, and the
macOS `.icns` CI puts in the app bundle.

[`packaging/social/make_social.py`](packaging/social/make_social.py) draws the social card,
[`docs/social.png`](docs/social.png) (1280 × 640), from the icon and `docs/synths.png`. It is
shown when the repository is linked once uploaded under **Settings › General › Social
preview**.

## Licence

MIT OR Apache-2.0. The Geist fonts are under the SIL Open Font License
([`assets/fonts/OFL.txt`](assets/fonts/OFL.txt)).
