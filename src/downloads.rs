//! The Downloads page: what Lidarr is getting for you, looks for, could not find or holds back.
//! There is no progress bar to draw, so how far one is stands in its line.

use marquee_plugin::HttpMethod;
use marquee_plugin::ui::{Body, Node, Tone};
use serde::Deserialize;

use crate::api::Answer;
use crate::load::Load;
use crate::nodes::{node, notice, row_button, section};
use crate::when::{ago, seconds};
use crate::words::{Words, fill};
use crate::{Eva, Job};

/// How eva-core's note on a download starts once it has sent the import to Lidarr.
const SENT_ON: &str = "Import sent";

/// `GET /downloads`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct List {
    /// It has a Lidarr.
    pub available: bool,
    pub active: Vec<Download>,
    pub waiting: Vec<Download>,
    pub not_found: Vec<Download>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Download {
    pub album_id: Option<i64>,
    pub artist: String,
    pub album: String,
    pub state: String,
    /// 0 to 1.
    pub progress: Option<f64>,
    pub size_bytes: Option<i64>,
    /// When it should be done, as an ISO 8601 time.
    pub eta: Option<String>,
    pub client: Option<String>,
    pub message: Option<String>,
    pub searched_at: Option<String>,
    /// Why eva-core did not import it by itself.
    pub import_note: Option<String>,
    /// One's own to search for again: approved, or one is an admin.
    pub may_act: bool,
}

impl Download {
    /// On its way with nothing for anyone to do.
    fn moving(&self) -> bool {
        matches!(self.state.as_str(), "queued" | "downloading" | "importing") || self.sent_on()
    }

    /// Lidarr held it back, and eva-core has told it to import it all the same.
    fn sent_on(&self) -> bool {
        self.state == "import" && self.import_note.as_deref().is_some_and(|n| n.starts_with(SENT_ON))
    }

    /// Lidarr held it back, and eva-core has not looked at it yet, as it does once a minute
    /// unless that is turned off.
    fn unchecked(&self) -> bool {
        self.state == "import" && self.import_note.is_none()
    }

    fn status(&self, w: &Words) -> &'static str {
        match self.state.as_str() {
            "import" if self.sent_on() => w.importing,
            "queued" => w.queued,
            "downloading" => w.downloading,
            "importing" => w.importing,
            "paused" => w.paused,
            "import" => w.held_back,
            "failed" => w.download_failed,
            _ => w.needs_a_look,
        }
    }

    fn progress(&self, w: &Words, now: i64) -> String {
        let downloading = self.state == "downloading";
        let left = self.eta.as_deref().and_then(seconds).map(|at| at - now).filter(|&s| downloading && s > 0);
        let parts = [
            Some(self.artist.clone()),
            self.progress.filter(|_| downloading).map(percent),
            self.size_bytes.filter(|&b| b > 0).map(size),
            left.map(|s| fill(w.minutes_left, (s + 59) / 60)),
            self.client.clone(),
        ];
        parts.into_iter().flatten().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

impl Load<List> {
    pub fn moving(&self) -> bool {
        self.data.as_ref().is_some_and(|l| l.active.iter().any(Download::moving))
    }

    /// Something may come of it without anyone, though not at once.
    pub fn expecting(&self) -> bool {
        self.data.as_ref().is_some_and(|l| !l.waiting.is_empty() || l.active.iter().any(Download::unchecked))
    }
}

pub fn percent(progress: f64) -> String {
    format!("{:.0}%", (progress * 100.0).clamp(0.0, 100.0))
}

fn size(bytes: i64) -> String {
    let mb = bytes as f64 / 1e6;
    if mb >= 1000.0 { format!("{:.1} GB", mb / 1000.0) } else { format!("{mb:.0} MB") }
}

impl Eva {
    pub fn downloads_page(&self) -> Vec<Node> {
        let w = self.words();
        self.downloads.page(w, w.loading_downloads, |list| {
            if !list.available {
                return vec![notice(w.no_downloads, w.no_lidarr, Tone::Plain, None)];
            }
            let now = marquee_plugin::now() / 1000;
            let (moving, held): (Vec<_>, Vec<_>) = list.active.iter().partition(|d| d.moving());
            let row = |d: &Download, line: String, tone, status: &str, again: bool| {
                let again = d.album_id.filter(|_| again && d.may_act);
                let buttons = again.iter().filter(|&&id| !self.jobs_has(&Job::SearchAgain(id))).map(|id| row_button(format!("search:{id}"), w.search_again)).collect();
                node(Body::Row { title: d.album.clone(), line, tone, status: status.into(), buttons })
            };
            let held = held.into_iter().map(|d| {
                let line = [d.artist.as_str(), d.import_note.as_deref().or(d.message.as_deref()).unwrap_or(""), match d.state.as_str() {
                    "import" if d.unchecked() => w.import_unchecked,
                    "import" => w.import_there,
                    _ => "",
                }];
                let line = line.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ");
                row(d, line, Tone::Attention, d.status(w), d.state == "failed")
            });
            let not_found = list.not_found.iter().map(|d| {
                let searched = d.searched_at.as_deref().and_then(seconds).map(|at| fill(w.searched, ago(w, now, at)));
                row(d, [Some(d.artist.clone()), searched].into_iter().flatten().collect::<Vec<_>>().join(" · "), Tone::Plain, "", true)
            });
            let sections = [
                (w.held, held.collect::<Vec<_>>()),
                (w.on_its_way, moving.into_iter().map(|d| row(d, d.progress(w, now), Tone::Plain, d.status(w), false)).collect()),
                (w.searching, list.waiting.iter().map(|d| row(d, d.artist.clone(), Tone::Plain, "", false)).collect()),
                (w.not_found, not_found.collect()),
            ];
            let page: Vec<Node> = sections.into_iter().filter(|(_, rows)| !rows.is_empty()).map(|(title, rows)| section(title, "", rows)).collect();
            if page.is_empty() { vec![notice(w.no_downloads, w.no_downloads_text, Tone::Plain, None)] } else { page }
        })
    }

    pub fn downloads_opened(&mut self) {
        self.ask(Job::Downloads, HttpMethod::Get, "/downloads", None);
    }

    pub fn downloads_pressed(&mut self, id: &str) {
        if id == "retry" {
            self.downloads_opened();
        } else if let Some(n) = id.strip_prefix("search:").and_then(|n| n.parse().ok()) {
            self.ask(Job::SearchAgain(n), HttpMethod::Post, &format!("/downloads/{n}/search"), None);
        }
    }

    pub fn search_again_answered(&mut self, answer: Answer) {
        let done = self.words().search_started;
        self.say_outcome(answer, done);
        self.downloads_opened();
    }
}
