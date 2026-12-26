//! Background work: fetching the synth list and screenshots, and one queue of installs and
//! removals, so downloads don't compete. Results come back to the screen as events.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;
use sha2::{Digest, Sha256};

use crate::catalog::{Release, Synth};
use crate::http::{Client, Error};
use crate::install::{self, Phase};
use crate::platform::{self, Platform};
use crate::privileged::{self, Op};
use crate::selfupdate;
use crate::state::{Record, Targets};

pub enum Job {
    Install {
        synth: Synth,
        release: Release,
        prev: Option<Record>,
        targets: Targets,
    },
    Remove {
        repo: String,
        record: Record,
    },
    /// Moves these synths' plugins to the folders `targets` names.
    Relocate {
        records: Vec<(String, Record)>,
        targets: Targets,
    },
}

pub enum Event {
    Synths(Result<Vec<Synth>, String>),
    Screenshot {
        url: String,
        image: Option<egui::ColorImage>,
    },
    Progress {
        repo: String,
        phase: Phase,
    },
    Installed {
        repo: String,
        result: Result<Record, String>,
    },
    Removed {
        repo: String,
        result: Result<(), String>,
    },
    Relocated {
        repos: Vec<String>,
        result: Result<Vec<(String, Record)>, String>,
    },
    Manager(ManagerEvent),
}

pub enum ManagerEvent {
    UpToDate,
    Available(Release),
    Downloading(u64, u64),
    /// Installed; start this to run it.
    Ready(String, PathBuf),
    Failed(String),
}

#[derive(Clone)]
pub struct Worker {
    client: Client,
    ctx: egui::Context,
    events: Sender<Event>,
    jobs: Sender<Job>,
}

impl Worker {
    pub fn start(ctx: egui::Context) -> (Self, Receiver<Event>) {
        let (events, rx) = channel();
        let (jobs, job_rx) = channel::<Job>();
        let w = Self {
            client: Client::new(),
            ctx,
            events,
            jobs,
        };
        let q = w.clone();
        std::thread::Builder::new()
            .name("installs".into())
            .spawn(move || {
                for job in job_rx {
                    q.run(job);
                }
            })
            .expect("spawn the install thread");
        (w, rx)
    }

    fn send(&self, e: Event) {
        let _ = self.events.send(e);
        self.ctx.request_repaint();
    }

    pub fn queue(&self, job: Job) {
        let repos = match &job {
            Job::Install { synth, .. } => vec![synth.repo.clone()],
            Job::Remove { repo, .. } => vec![repo.clone()],
            Job::Relocate { records, .. } => records.iter().map(|(r, _)| r.clone()).collect(),
        };
        for repo in repos {
            self.send(Event::Progress {
                repo,
                phase: Phase::Queued,
            });
        }
        let _ = self.jobs.send(job);
    }

    fn run(&self, job: Job) {
        match job {
            Job::Install {
                synth,
                release,
                prev,
                targets,
            } => {
                let repo = synth.repo.clone();
                let mut last = std::time::Instant::now();
                let result = install::install(
                    &self.client,
                    &synth,
                    &release,
                    prev.as_ref(),
                    &targets,
                    &platform::cache_dir(),
                    &mut |phase| {
                        // Progress at most every 50 ms, plus every change of phase.
                        let byte = matches!(phase, Phase::Downloading { .. });
                        if !byte || last.elapsed().as_millis() > 50 {
                            last = std::time::Instant::now();
                            self.send(Event::Progress {
                                repo: repo.clone(),
                                phase,
                            });
                        }
                    },
                    &mut |ops| self.elevated(&repo, ops, Phase::Installing),
                );
                self.send(Event::Installed { repo, result });
            }
            Job::Remove { repo, record } => {
                self.send(Event::Progress {
                    repo: repo.clone(),
                    phase: Phase::Removing,
                });
                let result = install::remove(&record, &mut |ops| {
                    self.elevated(&repo, ops, Phase::Removing)
                });
                self.send(Event::Removed { repo, result });
            }
            Job::Relocate { records, targets } => {
                let repos: Vec<String> = records.iter().map(|(r, _)| r.clone()).collect();
                let all = |phase: Phase| {
                    for repo in &repos {
                        self.send(Event::Progress {
                            repo: repo.clone(),
                            phase: phase.clone(),
                        });
                    }
                };
                all(Phase::Installing);
                let result = install::relocate(&records, &targets, &mut |ops| {
                    all(Phase::Permission);
                    let r = privileged::elevated(ops);
                    all(Phase::Installing);
                    r
                });
                self.send(Event::Relocated { repos, result });
            }
        }
    }

    /// Runs `ops` behind the system's permission prompt, showing that it waits on it.
    fn elevated(&self, repo: &str, ops: &[Op], after: Phase) -> Result<(), String> {
        self.send(Event::Progress {
            repo: repo.to_owned(),
            phase: Phase::Permission,
        });
        let result = privileged::elevated(ops);
        self.send(Event::Progress {
            repo: repo.to_owned(),
            phase: after,
        });
        result
    }

    pub fn refresh(&self, platform: Platform) {
        let w = self.clone();
        std::thread::spawn(move || {
            let result = crate::github::synths(&w.client, platform).map_err(|e| match e {
                Error::Network(_) => "OFFLINE".to_owned(),
                Error::RateLimited => "GITHUB RATE LIMIT".to_owned(),
                e => e.to_string().to_uppercase(),
            });
            if let Ok(list) = &result {
                let _ = crate::state::save(&synths_cache_path(), list);
            }
            w.send(Event::Synths(result));
        });
    }

    /// Loads a screenshot, from the disk cache when it has it.
    pub fn screenshot(&self, url: String) {
        let w = self.clone();
        std::thread::spawn(move || {
            let hash: String = Sha256::digest(url.as_bytes())[..12]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            let file = platform::cache_dir().join("screenshots").join(hash);
            let bytes = std::fs::read(&file).ok().or_else(|| {
                let b = w.client.bytes(&url).ok()?;
                let _ = std::fs::create_dir_all(file.parent()?);
                let _ = std::fs::write(&file, &b);
                Some(b)
            });
            let image = bytes.and_then(|b| decode(&b));
            w.send(Event::Screenshot { url, image });
        });
    }

    /// Looks for a newer manager; installs it straight away when `auto`.
    pub fn check_manager(&self, platform: Platform, auto: bool) {
        let w = self.clone();
        std::thread::spawn(move || match selfupdate::check(&w.client, platform) {
            Ok(None) => w.send(Event::Manager(ManagerEvent::UpToDate)),
            Ok(Some(release)) if auto => w.update_manager_now(&release),
            Ok(Some(release)) => w.send(Event::Manager(ManagerEvent::Available(release))),
            Err(e) => w.send(Event::Manager(ManagerEvent::Failed(e))),
        });
    }

    pub fn update_manager(&self, release: Release) {
        let w = self.clone();
        std::thread::spawn(move || w.update_manager_now(&release));
    }

    fn update_manager_now(&self, release: &Release) {
        let mut last = std::time::Instant::now();
        let result = selfupdate::apply(
            &self.client,
            release,
            &platform::cache_dir(),
            &mut |d, t| {
                if last.elapsed().as_millis() > 50 {
                    last = std::time::Instant::now();
                    self.send(Event::Manager(ManagerEvent::Downloading(d, t)));
                }
            },
        );
        self.send(Event::Manager(match result {
            Ok(path) => ManagerEvent::Ready(crate::version::display(&release.tag), path),
            Err(e) => ManagerEvent::Failed(e),
        }));
    }
}

pub fn synths_cache_path() -> PathBuf {
    platform::cache_dir().join("synths.json")
}

/// Decodes a PNG or JPEG, scaled down to at most 960 pixels wide.
pub fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width() > 960 {
        img.resize(
            960,
            960 * img.height() / img.width(),
            image::imageops::FilterType::Triangle,
        )
    } else {
        img
    };
    let rgba = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}
