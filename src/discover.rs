//! The Discover page: the artists eva-core picks for you, to open and ask for.

use marquee_plugin::HttpMethod;
use marquee_plugin::ui::{Body, Node, Tone, button};
use serde::Deserialize;

use crate::api::Answer;
use crate::load::Load;
use crate::nodes::{artist_tile, busy, node, notice, row_button, section, toned};
use crate::when::{ago, seconds};
use crate::words::{Words, fill};
use crate::{Eva, Job, Page};

/// `GET /discover`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Picks {
    status: Status,
    sections: Vec<Section>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Status {
    /// `running`, `ready`, `failed` or `never`.
    state: String,
    generated_at: Option<String>,
    error: Option<String>,
    /// What a running build is at ("artists like yours, 12 of 40").
    phase: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Section {
    title: String,
    items: Vec<Pick>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Pick {
    /// None for an artist of the library, which has a page of its own in the app.
    mbid: Option<String>,
    name: Option<String>,
    image_url: Option<String>,
    because_of: Option<Vec<String>>,
    note: Option<String>,
    tags: Vec<String>,
}

impl Pick {
    /// Why it was picked, or else what it is like.
    fn why(&self, w: &Words) -> String {
        match (self.because_of.as_deref(), &self.note) {
            (Some([first, ..]), _) => fill(w.because_of, first),
            (_, Some(note)) if !note.is_empty() => note.clone(),
            _ => self.tags.join(", "),
        }
    }
}

impl Load<Picks> {
    /// New picks are being made.
    pub fn building(&self) -> bool {
        self.data.as_ref().is_some_and(|p| p.status.state == "running")
    }
}

impl Eva {
    pub fn discover_page(&self) -> Vec<Node> {
        let w = self.words();
        if let Some(view) = self.views.get(&Page::Discover) {
            return self.artist_page(view, w.back_to_picks);
        }
        self.picks.page(w, w.loading_picks, |picks| {
            let s = &picks.status;
            let phase = s.phase.as_deref().unwrap_or("");
            let mut page = Vec::new();
            for sect in &picks.sections {
                // Those of the library are left out: they cannot be opened from here.
                let tiles: Vec<_> = sect.items.iter().filter_map(|p| Some(artist_tile(p.mbid.as_deref()?, p.name.as_deref()?, p.why(w), p.image_url.as_deref()))).collect();
                if !tiles.is_empty() {
                    page.push(section(&sect.title, "", vec![node(Body::Tiles { tiles })]));
                }
            }
            let failed = (s.state == "failed").then(|| fill(w.picks_failed, s.error.as_deref().unwrap_or("?")));
            if page.is_empty() {
                let again = Some(row_button("refresh", w.new_picks));
                return match failed {
                    _ if self.picks.building() => vec![busy(w.making_picks), toned(phase, Tone::Dim)],
                    Some(why) => vec![notice(w.no_picks, why, Tone::Attention, again)],
                    None => vec![notice(w.no_picks, w.no_picks_text, Tone::Plain, again)],
                };
            }
            if let Some(why) = failed {
                page.insert(0, toned(why, Tone::Attention));
            }
            if self.picks.building() {
                page.insert(0, toned([w.making_picks, phase].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · "), Tone::Dim));
            } else {
                let made = s.generated_at.as_deref().and_then(seconds).map(|at| fill(w.picks_made, ago(w, marquee_plugin::now() / 1000, at)));
                page.extend(made.map(|m| toned(m, Tone::Dim)));
                page.push(button("refresh", w.new_picks));
            }
            page
        })
    }

    pub fn discover_opened(&mut self) {
        if self.views.contains_key(&Page::Discover) {
            self.artist_opened(Page::Discover);
        } else {
            self.ask(Job::Discover, HttpMethod::Get, "/discover", None);
        }
    }

    pub fn discover_pressed(&mut self, id: &str) {
        if self.views.contains_key(&Page::Discover) {
            self.artist_pressed(Page::Discover, id);
        } else if id == "refresh" {
            self.ask(Job::Refresh, HttpMethod::Post, "/discover/refresh", None);
        } else if id == "retry" {
            self.discover_opened();
        } else if let Some(mbid) = id.strip_prefix("artist:") {
            let picks = self.picks.data.iter().flat_map(|p| &p.sections).flat_map(|s| &s.items);
            let name = picks.into_iter().find(|p| p.mbid.as_deref() == Some(mbid)).and_then(|p| p.name.clone());
            self.open_artist(Page::Discover, mbid, &name.unwrap_or_default());
        }
    }

    /// New picks were asked for. A conflict is a build under way already, which is as good.
    pub fn refresh_answered(&mut self, answer: Answer) {
        if !matches!(answer, Answer::Good { .. } | Answer::Conflict) {
            self.say_outcome(answer, "");
        }
        self.discover_opened();
    }
}
