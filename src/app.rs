//! The manager's one window: a header, the synth list and Bluebox-style tabs.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use eframe::egui::{
    self, Align2, CornerRadius, Rect, Sense, StrokeKind, TextureHandle, pos2, vec2,
};

use crate::catalog::{Kind, Release, Synth};
use crate::changelog::{Block, Note};
use crate::install::{self, Phase};
use crate::platform::{self, Platform};
use crate::selfupdate;
use crate::state::{self, Installed, Record, Scope, Settings, State, Targets, Theme};
use crate::style::{self, Cx, Dot, accent_text, fg, fg2, ink, muted, st};
use crate::version;
use crate::worker::{Event, Job, ManagerEvent, Worker};

const HEADER: f32 = 60.0;
const TABS: f32 = 80.0;
const MARGIN: f32 = 14.0;
const CARD: f32 = 248.0;
const SHOT_W: f32 = 352.0;
const SHOT_H: f32 = 200.0;
/// The most versions an open changelog shows; the rest are on GitHub.
const NOTES_MAX: usize = 8;
/// The height of a section heading (SYNTHS, FX) in the list.
const SECTION: f32 = 64.0;
/// The space between the header's counters.
const GAP: f32 = 32.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    All,
    Installed,
    Updates,
    Available,
    Settings,
}

const PAGES: [(Page, &str); 5] = [
    (Page::All, "ALL"),
    (Page::Installed, "INSTALLED"),
    (Page::Updates, "UPDATES"),
    (Page::Available, "NOT INSTALLED"),
    (Page::Settings, "SETTINGS"),
];

/// Where a synth stands, from its latest release and what is on the disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// No release with a build for this system.
    NoRelease,
    NotInstalled,
    UpToDate(String),
    /// A newer release than the one installed; `None` when the installed one is unknown.
    Outdated(Option<String>),
    /// Installed, but no release to compare it with.
    InstalledOnly(Option<String>),
}

pub fn status(synth: &Synth, installed: &Installed) -> Status {
    match (&synth.release, installed) {
        (None, Installed::No) => Status::NoRelease,
        (None, Installed::Version(v)) => Status::InstalledOnly(Some(v.clone())),
        (None, Installed::Unknown) => Status::InstalledOnly(None),
        (Some(_), Installed::No) => Status::NotInstalled,
        (Some(_), Installed::Unknown) => Status::Outdated(None),
        (Some(r), Installed::Version(v)) if version::is_newer(&r.tag, v) => {
            Status::Outdated(Some(v.clone()))
        }
        (Some(_), Installed::Version(v)) => Status::UpToDate(v.clone()),
    }
}

/// `s` with its pre-release as the latest release when it `follows` its pre-releases, and
/// pre-release notes only then (or for the `installed` one).
pub fn effective(s: &Synth, follows: bool, installed: Option<&str>) -> Synth {
    let mut s = s.clone();
    if follows && s.pre_release.is_some() {
        s.release.clone_from(&s.pre_release);
    }
    s.changelog
        .retain(|n| follows || !n.prerelease || installed == Some(n.tag.as_str()));
    s
}

enum Shot {
    Loading,
    Ready(TextureHandle),
    Failed,
}

enum Listing {
    Loading,
    Ready,
    Failed(String),
}

enum Manager {
    Checking,
    UpToDate,
    Available(Release),
    Downloading(u64, u64),
    Ready(String, PathBuf),
    Failed(String),
}

pub struct App {
    platform: Platform,
    worker: Worker,
    events: Receiver<Event>,
    settings: Settings,
    state: State,
    synths: Vec<Synth>,
    installed: HashMap<String, Installed>,
    listing: Listing,
    checked_at: Option<Instant>,
    shots: HashMap<String, Shot>,
    jobs: HashMap<String, Phase>,
    /// Synths whose changelog is open.
    expanded: HashSet<String>,
    /// Synths whose open changelog shows every version, not only the latest few.
    all_versions: HashSet<String>,
    errors: HashMap<String, String>,
    /// For the social card: status lines without version numbers, which go stale.
    hide_versions: bool,
    manager: Manager,
    page: Page,
    started: Instant,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        style::setup(&cc.egui_ctx);
        let (worker, events) = Worker::start(cc.egui_ctx.clone());
        let platform = Platform::current();
        let mut settings = state::load_settings();
        let migrated = settings.migrate(platform.os);
        if migrated {
            let _ = state::save(&state::settings_path(), &settings);
        }
        // Show the last list straight away; the fresh one replaces it.
        let synths: Vec<Synth> = std::fs::read(crate::worker::synths_cache_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut app = Self {
            platform,
            worker,
            events,
            state: state::load_state(),
            synths,
            installed: HashMap::new(),
            listing: Listing::Loading,
            checked_at: None,
            shots: HashMap::new(),
            jobs: HashMap::new(),
            // For documentation screenshots: open these synths' changelogs.
            expanded: std::env::var("ZEROSIZE_MANAGER_CHANGELOG")
                .map(|v| v.split(',').map(str::to_owned).collect())
                .unwrap_or_default(),
            all_versions: HashSet::new(),
            errors: HashMap::new(),
            hide_versions: std::env::var_os("ZEROSIZE_MANAGER_NO_VERSIONS").is_some(),
            manager: Manager::Checking,
            // For documentation screenshots: start on another tab.
            page: match std::env::var("ZEROSIZE_MANAGER_PAGE").as_deref() {
                Ok("installed") => Page::Installed,
                Ok("updates") => Page::Updates,
                Ok("available") => Page::Available,
                Ok("settings") => Page::Settings,
                _ => Page::All,
            },
            started: Instant::now(),
            settings,
        };
        if migrated {
            // Plugins installed where these settings no longer put them follow.
            app.relocate();
        }
        app.rescan();
        app.load_shots();
        app.refresh();
        app.worker
            .check_manager(platform, app.settings.auto_update_manager);
        app
    }

    fn targets(&self) -> Targets {
        self.settings.targets(self.platform)
    }

    fn refresh(&mut self) {
        self.listing = Listing::Loading;
        self.worker.refresh(self.platform);
    }

    /// Looks at the disk again for every synth.
    fn rescan(&mut self) {
        let targets = self.targets();
        self.installed = self
            .synths
            .iter()
            .map(|s| {
                let rec = self.state.installed.get(&s.repo);
                (
                    s.repo.clone(),
                    state::detect(s, rec, self.platform.os, &targets),
                )
            })
            .collect();
    }

    fn load_shots(&mut self) {
        for s in &self.synths {
            if let Some(url) = &s.screenshot_url
                && !self.shots.contains_key(url)
            {
                self.shots.insert(url.clone(), Shot::Loading);
                self.worker.screenshot(url.clone());
            }
        }
    }

    fn status_of(&self, s: &Synth) -> Status {
        status(
            &self.effective(s),
            self.installed.get(&s.repo).unwrap_or(&Installed::No),
        )
    }

    /// Whether `repo` is offered its pre-releases: all synths, or this one.
    fn follows_prereleases(&self, repo: &str) -> bool {
        self.settings.prereleases || self.settings.prerelease_synths.contains(repo)
    }

    /// The synth as this user sees it; see [`effective`].
    fn effective(&self, s: &Synth) -> Synth {
        let installed = match self.installed.get(&s.repo) {
            Some(Installed::Version(tag)) => Some(tag.as_str()),
            _ => None,
        };
        effective(s, self.follows_prereleases(&s.repo), installed)
    }

    fn save_state(&mut self) {
        if let Err(e) = state::save(&state::state_path(), &self.state) {
            self.errors
                .insert(String::new(), format!("cannot save the install list: {e}"));
        }
    }

    fn save_settings(&mut self) {
        let _ = state::save(&state::settings_path(), &self.settings);
    }

    fn handle(&mut self, ctx: &egui::Context, e: Event) {
        match e {
            Event::Synths(Ok(list)) => {
                self.synths = list;
                self.listing = Listing::Ready;
                self.checked_at = Some(Instant::now());
                self.rescan();
                self.load_shots();
            }
            Event::Synths(Err(e)) => self.listing = Listing::Failed(e),
            Event::Screenshot { url, image } => {
                let shot = image.map_or(Shot::Failed, |img| {
                    Shot::Ready(ctx.load_texture(&url, img, egui::TextureOptions::LINEAR))
                });
                self.shots.insert(url, shot);
            }
            Event::Progress { repo, phase } => {
                self.errors.remove(&repo);
                self.jobs.insert(repo, phase);
            }
            Event::Installed { repo, result } => {
                self.jobs.remove(&repo);
                match result {
                    Ok(record) => {
                        self.state.installed.insert(repo, record);
                        self.save_state();
                    }
                    Err(e) => {
                        self.errors.insert(repo, e);
                    }
                }
                self.rescan();
            }
            Event::Removed { repo, result } => {
                self.jobs.remove(&repo);
                match result {
                    Ok(()) => {
                        self.state.installed.remove(&repo);
                        self.save_state();
                    }
                    Err(e) => {
                        self.errors.insert(repo, e);
                    }
                }
                self.rescan();
            }
            Event::Relocated { repos, result } => {
                for repo in &repos {
                    self.jobs.remove(repo);
                }
                match result {
                    Ok(moved) => {
                        self.state.installed.extend(moved);
                        self.save_state();
                    }
                    Err(e) => {
                        for repo in repos {
                            self.errors
                                .insert(repo, format!("cannot move the plugins: {e}"));
                        }
                    }
                }
                self.rescan();
            }
            Event::Manager(m) => {
                self.manager = match m {
                    ManagerEvent::UpToDate => Manager::UpToDate,
                    ManagerEvent::Available(r) => Manager::Available(r),
                    ManagerEvent::Downloading(d, t) => Manager::Downloading(d, t),
                    ManagerEvent::Ready(v, p) => Manager::Ready(v, p),
                    ManagerEvent::Failed(e) => Manager::Failed(e),
                };
            }
        }
    }

    fn install(&mut self, repo: &str) {
        let Some(s) = self.synths.iter().find(|s| s.repo == repo) else {
            return;
        };
        if let Some(release) = self.effective(s).release {
            self.install_release(repo, release);
        }
    }

    /// Installs `release` of `repo`, whichever version it is: an older one replaces a
    /// newer one as an update would.
    fn install_release(&mut self, repo: &str, release: Release) {
        let Some(s) = self.synths.iter().find(|s| s.repo == repo) else {
            return;
        };
        if self.jobs.contains_key(repo) {
            return;
        }
        self.worker.queue(Job::Install {
            synth: s.clone(),
            release,
            prev: self.state.installed.get(repo).cloned(),
            targets: self.targets(),
        });
    }

    /// Moves installed plugins that are not in the folders the settings name now, all in
    /// one go: one permission prompt at most. Synths busy with another job are left.
    fn relocate(&mut self) {
        let records: Vec<(String, Record)> = self
            .state
            .installed
            .iter()
            .filter(|(repo, _)| !self.jobs.contains_key(*repo))
            .map(|(repo, r)| (repo.clone(), r.clone()))
            .collect();
        let targets = self.targets();
        let moved = install::relocation(&records, &targets).moved;
        if moved.is_empty() {
            return;
        }
        let records = records
            .into_iter()
            .filter(|(repo, _)| moved.iter().any(|(m, _)| m == repo))
            .collect();
        self.worker.queue(Job::Relocate { records, targets });
    }

    fn remove(&mut self, repo: &str) {
        if self.jobs.contains_key(repo) {
            return;
        }
        if let Some(record) = self.state.installed.get(repo).cloned() {
            self.worker.queue(Job::Remove {
                repo: repo.to_owned(),
                record,
            });
        }
    }

    fn repos_where(&self, f: impl Fn(&Status) -> bool) -> Vec<String> {
        self.synths
            .iter()
            .filter(|s| !self.jobs.contains_key(&s.repo) && f(&self.status_of(s)))
            .map(|s| s.repo.clone())
            .collect()
    }

    // ------------------------------------------------------------------ drawing

    fn header(&mut self, cx: &mut Cx, w: f32) {
        let y = HEADER / 2.0;
        cx.text(
            pos2(40.0, y),
            Align2::LEFT_CENTER,
            "ZEROSIZE",
            15.0,
            fg(),
            true,
            5.0,
        );

        let count = |f: &dyn Fn(&Status) -> bool| {
            self.synths.iter().filter(|s| f(&self.status_of(s))).count()
        };
        let of_kind = |k: Kind| self.synths.iter().filter(|s| s.kind == k).count();
        let (synths, fx) = (of_kind(Kind::Synth), of_kind(Kind::Fx));
        let installed = count(&|s| {
            matches!(
                s,
                Status::UpToDate(_) | Status::Outdated(_) | Status::InstalledOnly(_)
            )
        });
        let updates = count(&|s| matches!(s, Status::Outdated(_)));

        let (status, color) = match &self.listing {
            Listing::Loading => ("CHECKING GITHUB".to_owned(), fg2()),
            Listing::Failed(e) if self.synths.is_empty() => (e.clone(), accent_text()),
            Listing::Failed(e) => (format!("{e} · SAVED LIST"), accent_text()),
            Listing::Ready => {
                let mins = self.checked_at.map_or(0, |t| t.elapsed().as_secs() / 60);
                let ago = if mins == 0 {
                    "JUST NOW".to_owned()
                } else {
                    format!("{mins} MIN AGO")
                };
                (format!("CHECKED {ago}"), muted())
            }
        };

        // Right to left: refresh, update all, install all, the manager's own update.
        let top = y - style::BUTTON_H / 2.0;
        let mut right = w - 40.0;
        let mut place = |width: f32| {
            right -= width;
            let r = Rect::from_min_size(pos2(right, top), vec2(width, style::BUTTON_H));
            right -= 12.0;
            r
        };
        let busy = matches!(self.listing, Listing::Loading);
        let label = match self.listing {
            Listing::Loading => "CHECKING",
            Listing::Failed(_) => "RETRY",
            Listing::Ready => "REFRESH",
        };
        let failed = matches!(self.listing, Listing::Failed(_));
        let r = place(cx.button_width("CHECKING"));
        if cx.button(r, label, failed, !busy, "hdr-refresh") {
            self.refresh();
            self.rescan();
        }
        let outdated = self.repos_where(|s| matches!(s, Status::Outdated(_)));
        let label = format!("UPDATE ALL {}", outdated.len());
        let r = place(cx.button_width(&label));
        if cx.button(r, &label, true, !outdated.is_empty(), "hdr-update-all") {
            for repo in outdated {
                self.install(&repo);
            }
        }
        let missing = self.repos_where(|s| *s == Status::NotInstalled);
        let label = format!("INSTALL ALL {}", missing.len());
        let r = place(cx.button_width(&label));
        if cx.button(r, &label, true, !missing.is_empty(), "hdr-install-all") {
            for repo in missing {
                self.install(&repo);
            }
        }
        let capsule = match &self.manager {
            Manager::Available(r) => Some(format!("MANAGER {}", version::display(&r.tag))),
            Manager::Downloading(d, t) if *t > 0 => Some(format!("MANAGER {}%", d * 100 / t)),
            Manager::Downloading(..) => Some("MANAGER UPDATING".into()),
            Manager::Ready(v, _) => Some(format!("RESTART FOR {v}")),
            _ => None,
        };
        if let Some(label) = capsule {
            let r = place(cx.capsule_width(&label));
            if cx.capsule(r, &label, true, "hdr-manager") {
                match &self.manager {
                    Manager::Available(r) => {
                        self.worker.update_manager(r.clone());
                        self.manager = Manager::Downloading(0, 0);
                    }
                    Manager::Ready(_, path) if selfupdate::restart(path).is_ok() => {
                        cx.ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    _ => {}
                }
            }
        }
        // The counters, then the status line, in what the buttons leave.
        let mut x = 200.0;
        let counters = [
            ("SYNTHS", synths, false),
            ("FX", fx, false),
            ("INSTALLED", installed, false),
            ("UPDATES", updates, updates > 0),
        ];

        let width = |label: &str, n: usize| {
            cx.text_width(label, 13.0, true, 3.0)
                + 12.0
                + cx.text_width(&n.to_string(), 18.0, true, 1.0)
        };
        // FX only once there is one, and dropped first when the counters don't all fit.
        let all: f32 = counters
            .iter()
            .map(|&(l, n, _)| width(l, n) + GAP)
            .sum::<f32>()
            - GAP;
        let room = right - 24.0 - x;
        let fx_shown = fx > 0 && all <= room;
        for (label, n, hot) in counters
            .into_iter()
            .filter(|&(l, _, _)| l != "FX" || fx_shown)
        {
            // Only the counters that fit left of the buttons.
            if x + width(label, n) > right - 24.0 {
                break;
            }
            let r = cx.caption(pos2(x, y - 8.0), label, fg2());
            let v = cx.text(
                pos2(r.max.x + 12.0, y),
                Align2::LEFT_CENTER,
                &n.to_string(),
                18.0,
                if hot { accent_text() } else { fg() },
                true,
                1.0,
            );
            x = v.max.x + GAP;
        }
        // The status line.
        if x + cx.text_width(&status, 12.0, true, 2.0) < right - 12.0 {
            cx.text(
                pos2(x, y),
                Align2::LEFT_CENTER,
                &status,
                12.0,
                color,
                true,
                2.0,
            );
        }
    }

    fn tabs(&mut self, cx: &mut Cx, w: f32, h: f32) {
        cx.hline(MARGIN, w - MARGIN, h - MARGIN - TABS);
        let step = (w - 96.0) / PAGES.len() as f32;
        let updates = self
            .synths
            .iter()
            .filter(|s| matches!(self.status_of(s), Status::Outdated(_)))
            .count();
        for (i, (page, name)) in PAGES.iter().enumerate() {
            let c = pos2(48.0 + step * (i as f32 + 0.5), h - MARGIN - 36.0);
            let on = *page == self.page;
            let r = cx.text(
                c,
                Align2::CENTER_CENTER,
                name,
                15.0,
                if on { fg() } else { fg2() },
                true,
                3.5,
            );
            if on {
                cx.painter()
                    .circle_filled(pos2(c.x, h - MARGIN - 62.0), 4.0, style::accent());
            } else if *page == Page::Updates && updates > 0 {
                cx.painter().circle_stroke(
                    pos2(c.x, h - MARGIN - 62.0),
                    4.0,
                    st(1.0, style::accent()),
                );
            }
            let hit = cx.ui.interact(
                r.expand2(vec2(14.0, 18.0)),
                egui::Id::new(("tab", i)),
                Sense::click(),
            );
            if hit.hovered() {
                cx.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if hit.clicked() {
                self.page = *page;
            }
        }
    }

    /// The synths the page lists, instruments first, then effects.
    fn visible(&self) -> Vec<usize> {
        let mut rows: Vec<usize> = (0..self.synths.len())
            .filter(|&i| {
                let st = self.status_of(&self.synths[i]);
                match self.page {
                    Page::All | Page::Settings => true,
                    Page::Installed => matches!(
                        st,
                        Status::UpToDate(_) | Status::Outdated(_) | Status::InstalledOnly(_)
                    ),
                    Page::Updates => matches!(st, Status::Outdated(_)),
                    Page::Available => matches!(st, Status::NotInstalled | Status::NoRelease),
                }
            })
            .collect();
        rows.sort_by_key(|&i| self.synths[i].kind);
        rows
    }

    fn list(&mut self, ui: &mut egui::Ui, area: Rect) {
        let rows = self.visible();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.set_clip_rect(area);
        if rows.is_empty() {
            let cx = Cx { ui: &mut child };
            let msg = match (&self.listing, self.page) {
                (Listing::Loading, _) if self.synths.is_empty() => "LOOKING FOR SYNTHS",
                (Listing::Failed(_), _) if self.synths.is_empty() => {
                    "COULD NOT REACH GITHUB · TRY REFRESH"
                }
                (_, Page::Updates) => "EVERYTHING IS UP TO DATE",
                (_, Page::Installed) => "NOTHING INSTALLED YET",
                (_, Page::Available) => "EVERY SYNTH IS INSTALLED",
                _ => "NO SYNTHS",
            };
            cx.text(
                area.center(),
                Align2::CENTER_CENTER,
                msg,
                13.0,
                muted(),
                true,
                3.0,
            );
            return;
        }
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(&mut child, |ui| {
                let width = ui.available_width();
                // Sections only once there are effects: a list of synths alone needs none.
                let sections = self.synths.iter().any(|s| s.kind != Kind::Synth);
                let mut kind = None;
                for (k, &i) in rows.iter().enumerate() {
                    let first = kind != Some(self.synths[i].kind);
                    if sections && first {
                        kind = Some(self.synths[i].kind);
                        let (r, _) = ui.allocate_exact_size(vec2(width, SECTION), Sense::hover());
                        let cx = Cx { ui };
                        if k > 0 {
                            cx.hline(r.min.x + 34.0, r.max.x - 34.0, r.min.y);
                        }
                        cx.caption(
                            pos2(r.min.x + 34.0, r.max.y - 26.0),
                            self.synths[i].kind.label(),
                            fg2(),
                        );
                    }
                    let (rect, _) = ui.allocate_exact_size(vec2(width, CARD), Sense::hover());
                    if ui.is_rect_visible(rect) {
                        let mut cx = Cx { ui };
                        if k > 0 && !(sections && first) {
                            cx.hline(rect.min.x + 34.0, rect.max.x - 34.0, rect.min.y);
                        }
                        self.card(&mut cx, rect, i);
                    }
                    if self.expanded.contains(&self.synths[i].repo) {
                        // Drawn below the card, then claimed, so the list knows its height.
                        let top = rect.max.y;
                        let x0 = rect.min.x + 34.0 + SHOT_W + 40.0;
                        let x1 = rect.max.x - 40.0;
                        let mut cx = Cx { ui };
                        let bottom = self.changelog(&mut cx, i, x0, x1, top);
                        ui.allocate_exact_size(vec2(width, bottom - top), Sense::hover());
                    }
                }
            });
    }

    /// The open changelog of synth `i`, from `top` between `x0` and `x1`; returns where it
    /// ends. Versions newer than the installed one are marked; older ones are dimmed.
    fn changelog(&mut self, cx: &mut Cx, i: usize, x0: f32, x1: f32, top: f32) -> f32 {
        let synth = &self.effective(&self.synths[i]);
        let installed = match self.installed.get(&synth.repo) {
            Some(Installed::Version(tag)) => Some(tag.as_str()),
            _ => None,
        };
        let width = x1 - x0;
        let idle = !self.jobs.contains_key(&synth.repo);
        let all = self.all_versions.contains(&synth.repo);
        let shown = if all { usize::MAX } else { NOTES_MAX };
        let mut pick = None;
        let mut y = top + 4.0;
        for note in synth.changelog.iter().take(shown) {
            let (newer, current) = match installed {
                Some(t) => (
                    version::is_newer(&note.tag, t),
                    version::parse(&note.tag) == version::parse(t),
                ),
                None => (false, false),
            };
            let older = installed.is_some() && !newer && !current;
            let (body, strong) = if older {
                (muted(), muted())
            } else {
                (fg2(), fg())
            };
            let title = Self::note_title(note, newer, current);
            let r = cx.caption(
                pos2(x0, y),
                &title,
                if newer {
                    accent_text()
                } else if older {
                    muted()
                } else {
                    fg()
                },
            );
            if newer {
                cx.dot(pos2(x0 - 16.0, r.center().y + 1.0), Dot::Accent);
            }
            y = r.max.y + 12.0;
            // Any version with a download for this system can be installed from here,
            // older ones included; the one installed already says so in its title.
            if !current && let Some(release) = synth.versions.iter().find(|v| v.tag == note.tag) {
                let w = cx.button_width("INSTALL");
                let b = Rect::from_center_size(
                    pos2(x1 - w / 2.0, r.center().y),
                    vec2(w, style::BUTTON_H),
                );
                if cx.button(b, "INSTALL", newer, idle, (&synth.repo, &note.tag)) {
                    pick = Some(release.clone());
                }
                y = y.max(b.max.y + 8.0);
            }
            if note.blocks.is_empty() {
                y =
                    cx.paragraph(
                        pos2(x0, y),
                        "No notes for this release.",
                        14.0,
                        muted(),
                        width,
                        1,
                    )
                    .max
                    .y + 6.0;
            }
            for (k, b) in note.blocks.iter().enumerate() {
                match b {
                    Block::Heading(h) => {
                        if k > 0 {
                            y += 6.0;
                        }
                        let r = cx.text_fit(
                            pos2(x0, y),
                            Align2::LEFT_TOP,
                            &h.to_uppercase(),
                            11.0,
                            strong,
                            true,
                            2.5,
                            width,
                        );
                        y = r.max.y + 8.0;
                    }
                    Block::Bullet(t) => {
                        cx.painter()
                            .circle_filled(pos2(x0 + 3.0, y + 9.5), 2.0, body);
                        let r = cx.paragraph(
                            pos2(x0 + 16.0, y),
                            t,
                            14.0,
                            body,
                            width - 16.0,
                            usize::MAX,
                        );
                        y = r.max.y + 6.0;
                    }
                    Block::Text(t) => {
                        let r = cx.paragraph(pos2(x0, y), t, 14.0, body, width, usize::MAX);
                        y = r.max.y + 8.0;
                    }
                }
            }
            y += 20.0;
        }
        let more = synth.changelog.len().saturating_sub(NOTES_MAX);
        if more > 0 {
            let label = if all {
                "SHOW FEWER".to_owned()
            } else {
                format!("SHOW {more} OLDER")
            };
            let r = cx.caption(pos2(x0, y), &label, fg2());
            let resp = cx.ui.interact(
                r.expand(6.0),
                egui::Id::new((&synth.repo, "older")),
                Sense::click(),
            );
            if resp.hovered() {
                cx.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                if all {
                    self.all_versions.remove(&synth.repo);
                } else {
                    self.all_versions.insert(synth.repo.clone());
                }
            }
            y = r.max.y + 20.0;
        }
        if let Some(release) = pick {
            self.install_release(&synth.repo, release);
        }
        y + 12.0
    }

    fn note_title(note: &Note, newer: bool, current: bool) -> String {
        let mut t = version::display(&note.tag);
        if !note.date.is_empty() {
            t.push_str(" · ");
            t.push_str(&note.date);
        }
        if note.prerelease {
            t.push_str(" · PRE-RELEASE");
        }
        if newer {
            t.push_str(" · NEW");
        } else if current {
            t.push_str(" · INSTALLED");
        }
        t
    }

    fn card(&mut self, cx: &mut Cx, rect: Rect, i: usize) {
        let synth = self.effective(&self.synths[i]);
        let status = self.status_of(&synth);
        let time = self.started.elapsed().as_secs_f64();

        // The screenshot on its own: no frame or backdrop, just the picture with softly
        // rounded corners.
        let frame = Rect::from_min_size(
            pos2(rect.min.x + 34.0, rect.center().y - SHOT_H / 2.0),
            vec2(SHOT_W, SHOT_H),
        );
        match synth
            .screenshot_url
            .as_ref()
            .and_then(|u| self.shots.get(u))
        {
            Some(Shot::Ready(tex)) => {
                // Every picture fills the same tile, cropped (from the top, where the
                // synths keep their screens) rather than letterboxed.
                egui::Image::from_texture((tex.id(), tex.size_vec2()))
                    .uv(style::cover_uv(tex.size_vec2(), frame.size()))
                    .corner_radius(CornerRadius::same(6))
                    .paint_at(cx.ui, frame);
            }
            Some(Shot::Loading) => {
                cx.text(
                    frame.center(),
                    Align2::CENTER_CENTER,
                    "LOADING",
                    12.0,
                    muted(),
                    true,
                    3.0,
                );
            }
            _ => {
                cx.text(
                    frame.center(),
                    Align2::CENTER_CENTER,
                    "NO PICTURE",
                    12.0,
                    muted(),
                    true,
                    3.0,
                );
            }
        }

        // Name, status, description.
        let x = frame.max.x + 40.0;
        let right = rect.max.x - 40.0;
        let top = frame.min.y - 6.0;
        // The name row's right end: GET THE OS for synths that need one, and the
        // switch for following this synth's pre-releases, offered only while it has one
        // newer than its stable release (or follows them already), and not when all do.
        let own_pre = self.settings.prerelease_synths.contains(&synth.repo);
        let pre_w =
            if !self.settings.prereleases && (self.synths[i].pre_release.is_some() || own_pre) {
                cx.capsule_width("PRE-RELEASES")
            } else {
                0.0
            };
        let os_w = if synth.os_url.is_some() {
            cx.button_width("GET THE OS")
        } else {
            0.0
        };
        let tools: f32 = [pre_w, os_w]
            .iter()
            .filter(|w| **w > 0.0)
            .map(|w| w + 12.0)
            .sum();
        let name = cx.text_fit(
            pos2(x, top),
            Align2::LEFT_TOP,
            &synth.name,
            34.0,
            fg(),
            false,
            0.0,
            right - x - if tools > 0.0 { tools + 4.0 } else { 0.0 },
        );
        let mut tx = right;
        if pre_w > 0.0 {
            let r = Rect::from_center_size(
                pos2(tx - pre_w / 2.0, name.center().y),
                vec2(pre_w, style::BUTTON_H),
            );
            tx -= pre_w + 12.0;
            if cx.capsule(r, "PRE-RELEASES", own_pre, (&synth.repo, "pre")) {
                if own_pre {
                    self.settings.prerelease_synths.remove(&synth.repo);
                } else {
                    self.settings.prerelease_synths.insert(synth.repo.clone());
                }
                self.save_settings();
            }
        }
        if let Some(url) = &synth.os_url {
            let r = Rect::from_center_size(
                pos2(tx - os_w / 2.0, name.center().y),
                vec2(os_w, style::BUTTON_H),
            );
            if cx.button(r, "GET THE OS", false, true, (&synth.repo, "os")) {
                let _ = open::that(url);
            }
        }

        let latest = synth.release.as_ref().map(|r| version::display(&r.tag));
        let (dot, line, color) = match &status {
            Status::NoRelease => (
                Dot::Empty,
                format!("NO {} RELEASE YET", self.platform.label()),
                muted(),
            ),
            Status::NotInstalled => (
                Dot::Empty,
                format!("NOT INSTALLED · {}", latest.clone().unwrap_or_default()),
                fg2(),
            ),
            Status::UpToDate(v) => (
                Dot::Ink,
                format!("INSTALLED · {}", version::display(v)),
                fg2(),
            ),
            Status::InstalledOnly(v) => (
                Dot::Ink,
                format!(
                    "INSTALLED · {}",
                    v.as_deref()
                        .map_or("VERSION UNKNOWN".into(), version::display)
                ),
                fg2(),
            ),
            Status::Outdated(from) => (
                Dot::Accent,
                format!(
                    "UPDATE · {} > {}",
                    from.as_deref().map_or("UNKNOWN".into(), version::display),
                    latest.clone().unwrap_or_default()
                ),
                accent_text(),
            ),
        };
        let line = if self.hide_versions {
            line.split(" · ").next().unwrap_or_default().to_owned()
        } else {
            line
        };
        let sy = name.max.y + 14.0;
        cx.dot(pos2(x + 4.0, sy + 13.0 * 0.5 + 1.0), dot);
        let mut sr = cx.text_fit(
            pos2(x + 18.0, sy),
            Align2::LEFT_TOP,
            &line,
            13.0,
            color,
            true,
            3.0,
            right - x - 18.0,
        );
        if synth.release.as_ref().is_some_and(|r| r.prerelease) {
            sr = cx.text_fit(
                pos2(sr.max.x + 16.0, sy),
                Align2::LEFT_TOP,
                "PRE-RELEASE",
                13.0,
                muted(),
                true,
                3.0,
                right - sr.max.x - 16.0,
            );
        }
        let _ = sr;

        let desc = cx.paragraph(
            pos2(x, sy + 30.0),
            &synth.description,
            15.0,
            fg2(),
            right - x,
            3,
        );

        // The bottom row: progress or error on the left, actions on the right.
        let by = frame.max.y - style::BUTTON_H / 2.0;
        let mut bx = right;
        let busy = self.jobs.get(&synth.repo).cloned();
        let slot = |bx: &mut f32, w: f32| {
            *bx -= w;
            let r = Rect::from_min_size(
                pos2(*bx, by - style::BUTTON_H / 2.0),
                vec2(w, style::BUTTON_H),
            );
            *bx -= 12.0;
            r
        };
        let act = |cx: &mut Cx, bx: &mut f32, label: &str, strong: bool, enabled: bool| {
            let r = slot(bx, cx.button_width(label));
            cx.button(r, label, strong, enabled, (&synth.repo, label))
        };
        if act(cx, &mut bx, "GITHUB", false, true) {
            let _ = open::that(&synth.html_url);
        }
        if !synth.changelog.is_empty() {
            let open = self.expanded.contains(&synth.repo);
            let r = slot(&mut bx, cx.capsule_width("CHANGELOG"));
            if cx.capsule(r, "CHANGELOG", open, (&synth.repo, "CHANGELOG")) {
                if open {
                    self.expanded.remove(&synth.repo);
                } else {
                    self.expanded.insert(synth.repo.clone());
                }
            }
        }
        let idle = busy.is_none();
        let managed = self.state.installed.contains_key(&synth.repo);
        if managed && act(cx, &mut bx, "REMOVE", false, idle) {
            self.remove(&synth.repo);
        }
        let main = match &status {
            Status::NotInstalled => Some("INSTALL".to_owned()),
            Status::Outdated(_) => Some("UPDATE".to_owned()),
            // A newer pre-release installed, its pre-releases no longer followed: this
            // installs the stable release, so say which.
            Status::UpToDate(v) => match &synth.release {
                Some(r) if version::is_newer(v, &r.tag) => {
                    Some(format!("INSTALL {}", version::display(&r.tag)))
                }
                _ => Some("REINSTALL".to_owned()),
            },
            Status::NoRelease | Status::InstalledOnly(_) => None,
        };
        if let Some(label) = main {
            let strong = label != "REINSTALL";
            if act(cx, &mut bx, &label, strong, idle) {
                self.install(&synth.repo);
            }
        }

        let left_end = bx - 24.0;
        if let Some(phase) = busy {
            let (label, f) = match phase {
                Phase::Queued => ("WAITING".to_owned(), Some(0.0)),
                Phase::Downloading { done, total } if total > 0 => (
                    format!(
                        "DOWNLOADING {:.1} / {:.1} MB",
                        done as f64 / 1e6,
                        total as f64 / 1e6
                    ),
                    Some(done as f32 / total as f32),
                ),
                Phase::Downloading { done, .. } => {
                    (format!("DOWNLOADING {:.1} MB", done as f64 / 1e6), None)
                }
                Phase::Verifying => ("CHECKING".to_owned(), None),
                Phase::Installing => ("INSTALLING".to_owned(), None),
                Phase::Removing => ("REMOVING".to_owned(), None),
                Phase::Permission => ("WAITING FOR PERMISSION".to_owned(), None),
            };
            cx.text_fit(
                pos2(x, by - 10.0),
                Align2::LEFT_BOTTOM,
                &label,
                12.0,
                fg2(),
                true,
                2.0,
                left_end - x,
            );
            cx.progress(x, left_end.max(x + 120.0), by + 6.0, f, time);
            cx.ui.ctx().request_repaint();
        } else if let Some(err) = self.errors.get(&synth.repo) {
            cx.paragraph(
                pos2(x, by - 18.0),
                &format!("Failed: {err}"),
                13.0,
                accent_text(),
                (left_end - x).max(120.0),
                2,
            );
        } else if let Some(r) = &synth.release {
            let formats: Vec<&str> = self
                .platform
                .formats()
                .iter()
                .filter(|f| self.settings.formats.contains(f))
                .map(|f| f.label())
                .collect();
            let size = if r.asset.size > 0 {
                format!(" · {:.0} MB", r.asset.size as f64 / 1e6)
            } else {
                String::new()
            };
            // When space is short the size goes first, then the whole line: a cut-off
            // format name says nothing.
            let room = left_end - x;
            let text = [format!("{}{size}", formats.join("  ")), formats.join("  ")]
                .into_iter()
                .find(|t| cx.text_width(t, 12.0, true, 2.0) <= room);
            if let Some(text) = text
                && desc.max.y < by - 20.0
            {
                cx.text_fit(
                    pos2(x, by),
                    Align2::LEFT_CENTER,
                    &text,
                    12.0,
                    muted(),
                    true,
                    2.0,
                    left_end - x,
                );
            }
        }
    }

    fn settings_page(&mut self, ui: &mut egui::Ui, area: Rect) {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let mut cx = Cx { ui: &mut child };
        let x = area.min.x + 34.0;
        let vx = x + 260.0;
        let mut y = area.min.y + 40.0;
        let mut changed = false;

        cx.caption(pos2(x, y), "PLUGIN FORMATS", fg2());
        let mut cx_x = vx;
        for &f in self.platform.formats() {
            let on = self.settings.formats.contains(&f);
            let w = cx.capsule_width(f.label()).max(96.0);
            let r = Rect::from_min_size(
                pos2(cx_x, y + 8.0 - style::BUTTON_H / 2.0),
                vec2(w, style::BUTTON_H),
            );
            if cx.capsule(r, f.label(), on, ("fmt", f.ext())) {
                if on && self.settings.formats.len() > 1 {
                    self.settings.formats.remove(&f);
                } else {
                    self.settings.formats.insert(f);
                }
                changed = true;
            }
            cx_x += w + 12.0;
        }
        y += 60.0;

        cx.caption(pos2(x, y), "INSTALL FOR", fg2());
        let mut sx = vx;
        for (scope, label) in [(Scope::User, "THIS USER"), (Scope::AllUsers, "ALL USERS")] {
            let w = cx.capsule_width(label).max(150.0);
            let r = Rect::from_min_size(
                pos2(sx, y + 8.0 - style::BUTTON_H / 2.0),
                vec2(w, style::BUTTON_H),
            );
            if cx.capsule(r, label, self.settings.scope == scope, ("scope", label))
                && self.settings.scope != scope
            {
                self.settings.scope = scope;
                changed = true;
            }
            sx += w + 12.0;
        }
        let note = if self.settings.scope == Scope::AllUsers {
            let prompt = match self.platform.os {
                platform::Os::MacOs => "your Mac's administrator password",
                platform::Os::Windows => "the Windows administrator prompt",
                platform::Os::Linux => "the administrator prompt (polkit)",
            };
            Some(format!("Installs ask for {prompt}"))
        } else if self.settings.scope != Scope::recommended(self.platform.os) {
            Some("Most hosts don't scan these folders unless you add them".to_owned())
        } else {
            None
        };
        if let Some(note) = note {
            cx.text_fit(
                pos2(sx + 12.0, y + 8.0),
                Align2::LEFT_CENTER,
                &note,
                13.0,
                muted(),
                false,
                0.0,
                area.max.x - 34.0 - sx - 12.0,
            );
        }
        y += 60.0;

        let targets = self.targets();
        for &f in self.platform.formats() {
            cx.caption(pos2(x, y), &format!("{} FOLDER", f.label()), fg2());
            let dir = targets.plugin_dirs.get(&f);
            // CHANGE picks a folder of the user's own, RESET goes back to the default;
            // either moves what is installed (see `relocate`).
            let mut bx = area.max.x - 34.0;
            let mut slot = |cx: &Cx, label: &str| {
                let w = cx.button_width(label);
                bx -= w;
                let r = Rect::from_min_size(
                    pos2(bx, y + 8.0 - style::BUTTON_H / 2.0),
                    vec2(w, style::BUTTON_H),
                );
                bx -= 12.0;
                r
            };
            if let Some(d) = dir {
                let r = slot(&cx, "CHANGE");
                if cx.button(r, "CHANGE", false, true, ("folder", f.label()))
                    && let Some(picked) = rfd::FileDialog::new()
                        .set_title(format!("{} folder", f.label()))
                        .set_directory(d)
                        .pick_folder()
                {
                    self.settings.plugin_dirs.insert(f, picked);
                    changed = true;
                }
                if self.settings.plugin_dirs.contains_key(&f) {
                    let r = slot(&cx, "RESET");
                    if cx.button(r, "RESET", false, true, ("reset", f.label())) {
                        self.settings.plugin_dirs.remove(&f);
                        changed = true;
                    }
                }
            }
            let shown = dir.map_or_else(|| "NOT INSTALLED".to_owned(), |d| platform::shown(d));
            cx.text_fit(
                pos2(vx, y - 2.0),
                Align2::LEFT_TOP,
                &shown,
                15.0,
                fg(),
                false,
                0.0,
                bx - 12.0 - vx,
            );
            y += 52.0;
        }
        cx.caption(pos2(x, y), "EXTRA FILES", fg2());
        cx.text_fit(
            pos2(vx, y - 2.0),
            Align2::LEFT_TOP,
            &platform::shown(&targets.data_root),
            15.0,
            fg(),
            false,
            0.0,
            area.max.x - 34.0 - vx,
        );
        y += 26.0;
        cx.paragraph(
            pos2(vx, y),
            "Standalone apps and sound libraries go in a folder per synth here, for this user. A changed plugin folder applies to all synths: what is installed moves there, with the administrator prompt if the folder needs it. Make sure your host scans it. On macOS the manager also clears the quarantine flag from everything it installs.",
            13.0,
            muted(),
            (area.max.x - 40.0 - vx).max(200.0),
            3,
        );
        y += 76.0;
        cx.hline(x, area.max.x - 34.0, y);
        y += 36.0;

        cx.caption(pos2(x, y), "THEME", fg2());
        let mut sx = vx;
        for (theme, label) in [
            (Theme::Light, "LIGHT"),
            (Theme::Dark, "DARK"),
            (Theme::System, "SYSTEM"),
        ] {
            let w = cx.capsule_width(label).max(120.0);
            let r = Rect::from_min_size(
                pos2(sx, y + 8.0 - style::BUTTON_H / 2.0),
                vec2(w, style::BUTTON_H),
            );
            if cx.capsule(r, label, self.settings.theme == theme, ("theme", label))
                && self.settings.theme != theme
            {
                self.settings.theme = theme;
                changed = true;
            }
            sx += w + 12.0;
        }
        y += 60.0;

        cx.caption(pos2(x, y), "RELEASES", fg2());
        let r = Rect::from_min_size(
            pos2(vx, y + 8.0 - style::BUTTON_H / 2.0),
            vec2(200.0, style::BUTTON_H),
        );
        if cx.capsule(r, "PRE-RELEASES", self.settings.prereleases, "pre") {
            self.settings.prereleases = !self.settings.prereleases;
            changed = true;
        }
        let note = if self.settings.prereleases {
            "Every synth offers its pre-releases"
        } else {
            "Or per synth: PRE-RELEASES on its card, when it has one"
        };
        cx.text_fit(
            pos2(r.max.x + 12.0, y + 8.0),
            Align2::LEFT_CENTER,
            note,
            13.0,
            muted(),
            false,
            0.0,
            area.max.x - 34.0 - r.max.x - 12.0,
        );
        y += 60.0;
        cx.caption(pos2(x, y), "MANAGER", fg2());
        let r = Rect::from_min_size(
            pos2(vx, y + 8.0 - style::BUTTON_H / 2.0),
            vec2(200.0, style::BUTTON_H),
        );
        if cx.capsule(r, "AUTO-UPDATE", self.settings.auto_update_manager, "auto") {
            self.settings.auto_update_manager = !self.settings.auto_update_manager;
            changed = true;
        }
        let r = Rect::from_min_size(
            pos2(vx + 212.0, y + 8.0 - style::BUTTON_H / 2.0),
            vec2(200.0, style::BUTTON_H),
        );
        let checking = matches!(self.manager, Manager::Checking | Manager::Downloading(..));
        if cx.button(r, "CHECK NOW", false, !checking, "check-manager") {
            self.manager = Manager::Checking;
            self.worker
                .check_manager(self.platform, self.settings.auto_update_manager);
        }
        y += 44.0;
        let (line, color) = match &self.manager {
            Manager::Checking => ("CHECKING FOR A NEWER MANAGER".to_owned(), fg2()),
            Manager::UpToDate => (format!("{} IS THE LATEST", selfupdate::CURRENT), muted()),
            Manager::Available(r) => (
                format!("{} AVAILABLE", version::display(&r.tag)),
                accent_text(),
            ),
            Manager::Downloading(..) => ("DOWNLOADING THE UPDATE".to_owned(), fg2()),
            Manager::Ready(v, _) => (format!("{v} INSTALLED · RESTART TO USE IT"), accent_text()),
            Manager::Failed(e) => (
                format!("UPDATE CHECK FAILED · {}", e.to_uppercase()),
                accent_text(),
            ),
        };
        cx.text_fit(
            pos2(vx, y),
            Align2::LEFT_TOP,
            &format!(
                "VERSION {} · {} · {line}",
                selfupdate::CURRENT,
                self.platform.label()
            ),
            12.0,
            color,
            true,
            2.0,
            area.max.x - 34.0 - vx,
        );
        if let Some(e) = self.errors.get("") {
            y += 30.0;
            cx.text_fit(
                pos2(vx, y),
                Align2::LEFT_TOP,
                e,
                13.0,
                accent_text(),
                false,
                0.0,
                area.max.x - 34.0 - vx,
            );
        }

        if changed {
            self.save_settings();
            // A new scope or folder: what is installed moves there.
            self.relocate();
            self.rescan();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(e) = self.events.try_recv() {
            self.handle(ctx, e);
        }
        let dark = match self.settings.theme {
            Theme::Light => false,
            Theme::Dark => true,
            Theme::System => ctx.system_theme() == Some(egui::Theme::Dark),
        };
        style::set_dark(ctx, dark);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(style::bg()))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let (w, h) = (full.width(), full.height());
                {
                    let mut cx = Cx { ui };
                    // Bluebox's faceplate: a rounded outline below the header.
                    let plate =
                        Rect::from_min_max(pos2(MARGIN, HEADER), pos2(w - MARGIN, h - MARGIN));
                    cx.painter().rect_stroke(
                        plate,
                        CornerRadius::same(6),
                        st(1.0, ink(0.3)),
                        StrokeKind::Inside,
                    );
                    self.header(&mut cx, w);
                    self.tabs(&mut cx, w, h);
                }
                let area = Rect::from_min_max(
                    pos2(MARGIN + 1.0, HEADER + 10.0),
                    pos2(w - MARGIN - 1.0, h - MARGIN - TABS - 2.0),
                );
                if self.page == Page::Settings {
                    self.settings_page(ui, area);
                } else {
                    self.list(ui, area);
                }
            });
        // Keep "checked N min ago" current.
        ctx.request_repaint_after(std::time::Duration::from_secs(30));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Asset;
    use crate::platform::Format;

    fn synth(tag: Option<&str>) -> Synth {
        Synth {
            repo: "vxt".into(),
            name: "VXT Emulator".into(),
            description: String::new(),
            screenshot_url: None,
            plugins: vec!["VXT Emulator".into()],
            formerly: Vec::new(),
            kind: crate::catalog::Kind::Synth,
            html_url: String::new(),
            os_url: None,
            changelog: Vec::new(),
            versions: Vec::new(),
            pre_release: None,
            release: tag.map(|t| Release {
                tag: t.into(),
                prerelease: false,
                html_url: String::new(),
                asset: Asset {
                    name: "a.zip".into(),
                    url: String::new(),
                    size: 0,
                },
                checksums: None,
            }),
        }
    }

    #[test]
    fn following_a_synths_pre_releases() {
        use crate::changelog::Note;
        let note = |tag: &str, prerelease: bool| Note {
            tag: tag.into(),
            date: String::new(),
            prerelease,
            blocks: Vec::new(),
        };
        let mut s = synth(Some("v0.2.4"));
        s.pre_release = synth(Some("v0.3.0-beta.1")).release;
        s.changelog = vec![
            note("v0.3.0-beta.2", true),
            note("v0.3.0-beta.1", true),
            note("v0.2.4", false),
        ];
        let tags = |s: &Synth| {
            s.changelog
                .iter()
                .map(|n| n.tag.clone())
                .collect::<Vec<_>>()
        };

        let stable = effective(&s, false, None);
        assert_eq!(stable.release.as_ref().unwrap().tag, "v0.2.4");
        assert_eq!(tags(&stable), ["v0.2.4"]);

        let follows = effective(&s, true, None);
        assert_eq!(follows.release.as_ref().unwrap().tag, "v0.3.0-beta.1");
        assert_eq!(tags(&follows).len(), 3);

        // Not following, but a beta installed: its notes stay.
        let installed = effective(&s, false, Some("v0.3.0-beta.1"));
        assert_eq!(tags(&installed), ["v0.3.0-beta.1", "v0.2.4"]);

        // Following, with no pre-release newer than the stable one.
        s.pre_release = None;
        assert_eq!(effective(&s, true, None).release.unwrap().tag, "v0.2.4");
    }

    #[test]
    fn statuses() {
        let v = |s: &str| Installed::Version(s.into());
        assert_eq!(status(&synth(None), &Installed::No), Status::NoRelease);
        assert_eq!(
            status(&synth(Some("v0.2.4")), &Installed::No),
            Status::NotInstalled
        );
        assert_eq!(
            status(&synth(Some("v0.2.4")), &v("v0.2.4")),
            Status::UpToDate("v0.2.4".into())
        );
        assert_eq!(
            status(&synth(Some("v0.2.4")), &v("v0.2.0")),
            Status::Outdated(Some("v0.2.0".into()))
        );
        assert_eq!(
            status(&synth(Some("v0.2.4")), &Installed::Unknown),
            Status::Outdated(None)
        );
        // A pre-release installed, then pre-releases turned off: not a downgrade.
        assert_eq!(
            status(&synth(Some("v0.1.1")), &v("v0.1.2")),
            Status::UpToDate("v0.1.2".into())
        );
        assert_eq!(
            status(&synth(None), &v("v1")),
            Status::InstalledOnly(Some("v1".into()))
        );
    }

    #[test]
    fn every_format_is_named() {
        for f in Format::ALL {
            assert_ne!(f.label(), "");
        }
    }
}
