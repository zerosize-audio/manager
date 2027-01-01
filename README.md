# Zerosize Audio

Installs and updates the [zerosize-audio](https://github.com/zerosize-audio) synths on
macOS, Windows and Linux, and keeps itself up to date.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/synths-dark.png"><img src="docs/synths.png" alt="The synth list"></picture>

Each synth shows a screenshot, a description, the latest release and whether it is
installed, up to date or out of date. **INSTALL ALL** installs every synth you don't have
yet; **UPDATE ALL** updates every outdated one. The tabs along the bottom filter the list,
as in Bluebox, whose look the manager borrows (in black on white).

**CHANGELOG** opens a synth's release notes below its card, newest version first. When
the synth is out of date, the versions you don't have yet are marked **NEW** and the one
you have is marked **INSTALLED**; older ones are dimmed. The notes are the GitHub release
notes, so a release with an empty description shows none. The latest eight versions are
shown; **SHOW OLDER** lists the rest.

Every version with a download for your system has its own **INSTALL** button, so you can go
back to an older one. It replaces the installed version just as an update would, and the card
then offers **UPDATE** to the latest again.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/changelog-dark.png"><img src="docs/changelog.png" alt="A changelog"></picture>

**SETTINGS › THEME** switches between the black-on-white look and a dark one, or follows
your system's setting. The screenshots in this README follow your GitHub theme.

![The dark theme](docs/synths-dark.png)

| | |
|---|---|
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/updates-dark.png"><img src="docs/updates.png" alt="Updates"></picture> **UPDATES**: what has a newer release | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/settings-dark.png"><img src="docs/settings.png" alt="Settings"></picture> **SETTINGS**: formats, folders, pre-releases, self-update |

## The synths

Every synth the organisation shares, as of December 2026. The manager lists each one that has a release for your system.

| | |
|---|---|
| <a href="https://github.com/zerosize-audio/vxt"><img src="https://raw.githubusercontent.com/zerosize-audio/vxt/HEAD/docs/media/hd-home.png" width="360" alt="VXT"></a> | **[VXT](https://github.com/zerosize-audio/vxt)**<br>A Roland V-Synth XT that runs Roland's own OS. The SH-4 CPU and ESP effects chips are emulated closely enough for the original firmware to boot and make the sound. Bring the OS update ZIP from Roland's website. |
| <a href="https://github.com/zerosize-audio/bluebox"><img src="https://raw.githubusercontent.com/zerosize-audio/bluebox/HEAD/docs/screenshots/home.png" width="360" alt="bluebox"></a> | **[bluebox](https://github.com/zerosize-audio/bluebox)**<br>The DSI Evolver desktop synthesizer, emulated at the hardware level: the PIC18 and ADSP-2191 run the instrument's unmodified firmware, and the analog voices are modelled at component level. Thru-zero FM and twelve filter models on top. |
| <a href="https://github.com/zerosize-audio/zs-16"><img src="https://raw.githubusercontent.com/zerosize-audio/zs-16/HEAD/docs/panel.jpg" width="360" alt="ZS-16"></a> | **[ZS-16](https://github.com/zerosize-audio/zs-16)**<br>A TBD-compatible groovebox. It compiles the open-source CTAG TBD DSP engine and wraps it in a playable copy of the TBD-16 front panel, so the GrooveBoxRack and its sound processors run in your DAW. |
| <a href="https://github.com/zerosize-audio/digicore"><img src="https://raw.githubusercontent.com/zerosize-audio/digicore/HEAD/docs/media/play.png" width="360" alt="digicore"></a> | **[digicore](https://github.com/zerosize-audio/digicore)**<br>A lo-fi break mangler based on the Pikocore firmware by Zack Scholl. Drum loops play through 8-bit, 24 kHz sample memory and get chopped, repeated, reversed, stretched and gated in time with your song. |
| <a href="https://github.com/zerosize-audio/heliosyn"><img src="https://raw.githubusercontent.com/zerosize-audio/heliosyn/HEAD/docs/media/home.png" width="360" alt="heliosyn"></a> | **[heliosyn](https://github.com/zerosize-audio/heliosyn)**<br>A JoMoX SunSyn that runs JoMoX's own OS. The PIC17C44 and TMS320C25 processors are emulated, so the original OS boots and plays the voices, and the analog VCOs, filter and VCA are modelled. Bring the OS update from JoMoX's website. |
| <a href="https://github.com/zerosize-audio/gizmo"><img src="https://raw.githubusercontent.com/zerosize-audio/gizmo/HEAD/docs/screenshots/home.png" width="360" alt="gizmo"></a> | **[gizmo](https://github.com/zerosize-audio/gizmo)**<br>An Ensoniq Fizmo that runs Ensoniq's own OS. The MC68340 processor, the 48-voice OTTO48 and the ESP2 effects chip are emulated closely enough for the OS update you bring to boot and make the sound. It comes with a wave ROM of its own. |
| <a href="https://github.com/zerosize-audio/k5000rs"><img src="https://raw.githubusercontent.com/zerosize-audio/k5000rs/HEAD/docs/screenshots/home.png" width="360" alt="k5000rs"></a> | **[k5000rs](https://github.com/zerosize-audio/k5000rs)**<br>A Kawai K5000W that runs Kawai's own OS 4.03. The FR30 processor, the K018 additive chip and the K015 tone generators are emulated, and every edit is sent to the running OS as real K5000 SysEx. Bring the OS file; an open sample ROM is built in. |
| <a href="https://github.com/zerosize-audio/spacelab"><img src="https://raw.githubusercontent.com/zerosize-audio/spacelab/ac95a3693b98d5a7848b4ee4334bd6acba286b42/docs/editor.jpg" width="360" alt="spacelab"></a> | **[spacelab](https://github.com/zerosize-audio/spacelab)**<br>A patchable model of the Buchla Skylab system: ten modules, 176 sockets, cables you drag between them and four voices. Pre-alpha, for Apple silicon Macs and Linux only. Not affiliated with Buchla. |
| <a href="https://github.com/zerosize-audio/eight-rs"><img src="https://raw.githubusercontent.com/zerosize-audio/eight-rs/HEAD/docs/media/home.png" width="360" alt="eight-rs"></a> | **[eight-rs](https://github.com/zerosize-audio/eight-rs)**<br>A Yamaha FS1R: eight FM operators and eight formant operators in each of four parts, so it does glassy electric pianos as well as vowels and choirs. The sound comes from FSVR, an open-source rewrite of the FS1R's engine. It plays without a ROM; bring an EPROM image for the factory library. |

### FX

The effects are listed in a section of their own, after the synths.

| | |
|---|---|
| <a href="https://github.com/zerosize-audio/array"><img src="https://raw.githubusercontent.com/zerosize-audio/array/HEAD/docs/media/sound.png" width="360" alt="array"></a> | **[array](https://github.com/zerosize-audio/array)**<br>An audio effect that puts up to 16 cursors on a pad and gives each its own voice: a string, a filter band, a tape head, a grain, a partial or a point in a room. Three slots run one engine each, tied together by a modulation graph and a 4x4 grid of scenes. |
| <a href="https://github.com/zerosize-audio/polysat"><img src="https://raw.githubusercontent.com/zerosize-audio/polysat/HEAD/plugin/docs/sound.png" width="360" alt="polysat"></a> | **[polysat](https://github.com/zerosize-audio/polysat)**<br>A saturator with three types of saturation: a polynomial that cannot alias below 20 kHz, tanh, and tanh on three bands. It lights the part of the curve your sound uses and shows the harmonics it makes. Mid and side can have knobs of their own. |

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
against the release's `SHA256SUMS` when there is one, and copies its plugins to the
folders hosts scan without being told:

| | VST3 | CLAP | AU |
|---|---|---|---|
| macOS | `~/Library/Audio/Plug-Ins/VST3` | `~/Library/Audio/Plug-Ins/CLAP` | `~/Library/Audio/Plug-Ins/Components` |
| Windows | `C:\Program Files\Common Files\VST3` | `C:\Program Files\Common Files\CLAP` | |
| Linux | `~/.vst3` | `~/.clap` | |

On macOS and Linux these are your own folders, so installs need no administrator rights.
On Windows they are shared by all users, so each install asks once with the UAC prompt.
Windows also has per-user folders (`%LOCALAPPDATA%\Programs\Common\VST3` and `…\CLAP`), but
most hosts don't scan them unless you add them. Managers before 0.1.13 installed there; on
its first start 0.1.13 moves those plugins to `Common Files`, with one UAC prompt for all of
them. If you refuse it, they stay where they are and move on their next update.

Everything else in the archive (standalone apps, sound libraries such as ZS-16's
`sdcard_image`) goes to the synth's folder in the shared data folder:
`~/Library/Application Support/zerosize-audio/<Synth>`, `%APPDATA%\zerosize-audio\<Synth>`
or `~/.local/share/zerosize-audio/<Synth>`, which is where the synths look for it.

### This user or all users

SETTINGS › INSTALL FOR chooses between the two. On macOS and Linux, **ALL USERS** installs
plugins to the system folders (`/Library/Audio/Plug-Ins/…`, `/usr/lib/vst3` and
`/usr/lib/clap`), and each install asks once with the system's own prompt: the
administrator password dialog on macOS, polkit (`pkexec`) on Linux. On Windows ALL USERS is
the default and **THIS USER** picks the per-user folders above. The prompt also appears for
THIS USER if a plugin folder exists but isn't yours (some installers leave
`~/Library/Audio/Plug-Ins/Components` owned by an administrator). Switching moves the
installed synths' plugins to the new folders straight away, with one prompt for all of them
when it needs one.

On macOS the manager clears the quarantine flag (`com.apple.quarantine`) from every
plugin and standalone app it installs, so hosts load them without Gatekeeper's warning.
Windows and Linux have no such flag; elevated installs on Windows also run `Unblock-File`.

An update replaces the plugin bundles and the files the previous version installed.
Removing a synth deletes only what the manager put there: presets you saved in the same
folder stay.

To install a format somewhere else, press **CHANGE** beside its folder in SETTINGS and pick
one; **RESET** goes back to the default. The synths already installed move to the new
folder straight away, with the administrator prompt if it needs one. Make sure your host
scans the folder you pick. The manager keeps its records in its config folder
(`installed.json`, `settings.json` under `zerosize-audio/manager`); the chosen folders are
saved in `settings.json` as `plugin_dirs`.

Plugins found in the usual folders that the manager did not install count as
"version unknown" and are offered an update.

## Which synths are listed

[`catalog.json`](catalog.json) names the synths, with their descriptions, screenshots and
plugin names.

An effect is marked `"kind": "fx"` and is listed under **FX**, after the synths; the header
counts it separately. Entries without a `kind` are synths, and so are repositories the
manager finds by itself.

A renamed synth lists its old plugin names under `formerly`. Installing it removes those
copies in the formats being installed, whoever put them there, so hosts don't find the same
plugin twice. Its `repo` keeps the old repository name, which GitHub redirects: that is what
existing installs are recorded under. The new name goes in `exclude`, so the synth isn't
listed twice.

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
[`docs/social.png`](docs/social.png) (1280 × 640), from the icon and `docs/social-app.png`:
the synth list with nothing installed, taken with `ZEROSIZE_MANAGER_NO_VERSIONS=1` so that
no version numbers show and the card doesn't go stale with each release. It is shown when
the repository is linked once uploaded under **Settings › General › Social preview**.

## Licence

MIT OR Apache-2.0. The Geist fonts are under the SIL Open Font License
([`assets/fonts/OFL.txt`](assets/fonts/OFL.txt)).
