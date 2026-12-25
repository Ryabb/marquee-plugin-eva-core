//! An artist's releases, in the library or not, to ask for one or all of them. Shown in place of
//! the page it was opened from, as a plugin cannot open a page of its own from another.

use std::collections::BTreeSet;

use marquee_plugin::HttpMethod;
use marquee_plugin::ui::{Body, Node, Tone, button, text};
use serde::Deserialize;
use serde_json::json;

use crate::api::{self, Answer};
use crate::downloads::percent;
use crate::load::{BUSY_RETRY, Load};
use crate::nodes::{node, row_button, section, toned};
use crate::words::{Words, fill};
use crate::{Eva, Job, Page};

/// Releases shown of each kind until all are asked for, and at most then.
pub const SHOWN: usize = 25;
const MOST: usize = 400;

/// `GET /catalog/artists/{mbid}`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Artist {
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub area: Option<String>,
    pub begin: Option<String>,
    pub disambiguation: Option<String>,
    pub releases: Vec<Release>,
    pub fetch: Fetch,
    /// What is missing from it, when MusicBrainz was too busy to say.
    pub notice: Option<String>,
}

impl Artist {
    /// The releases did not come, which is not to say there are none.
    fn cut_short(&self) -> bool {
        self.notice.is_some() && self.releases.is_empty()
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Fetch {
    /// It has a Lidarr.
    pub available: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Release {
    pub mbid: String,
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub secondary_types: Option<Vec<String>>,
    pub first_release_date: Option<String>,
    /// `library`, or what Lidarr says of it; none when it knows nothing.
    pub state: Option<String>,
    /// 0 to 1 while downloading.
    pub dl: Option<f64>,
}

impl Release {
    /// Neither here nor on its way, so it can be asked for.
    fn missing(&self) -> bool {
        matches!(self.state.as_deref(), None | Some("unmonitored" | "failed"))
    }

    fn moving(&self) -> bool {
        matches!(self.state.as_deref(), Some("queued" | "downloading" | "importing"))
    }

    fn searched_for(&self) -> bool {
        self.state.as_deref() == Some("searching")
    }

    fn status(&self, w: &Words) -> &'static str {
        match self.state.as_deref() {
            None | Some("unmonitored") => "",
            Some("library" | "complete") => w.in_library,
            Some("partial") => w.partly_here,
            Some("queued") => w.queued,
            Some("downloading") => w.downloading,
            Some("importing") => w.importing,
            Some("searching") => w.searching,
            Some("failed") => w.download_failed,
            Some(_) => w.needs_a_look,
        }
    }

    fn year(&self) -> &str {
        self.first_release_date.as_deref().and_then(|d| d.get(..4)).unwrap_or("")
    }
}

/// An artist opened from a page, until the way back is pressed.
#[derive(Debug, Default)]
pub struct View {
    pub mbid: String,
    /// As the page it was opened from had it, until eva-core answers.
    name: String,
    pub load: Load<Artist>,
    all: bool,
    /// Asked whether really everything.
    confirming: bool,
    /// Taken by eva-core and not in Lidarr's answers yet: releases, or "" for all.
    sent: BTreeSet<String>,
    /// Answers in a row without the releases.
    cut_short: usize,
}

impl View {
    pub fn of(mbid: &str, name: &str) -> View {
        View { mbid: mbid.into(), name: name.into(), ..View::default() }
    }

    fn name(&self) -> &str {
        self.load.data.as_ref().and_then(|a| a.name.as_deref()).unwrap_or(&self.name)
    }

    /// Seconds until it is worth reading again; `None` when nothing is expected to change.
    pub fn again(&self, watched: bool) -> Option<u64> {
        if let Some(i) = self.cut_short.checked_sub(1) {
            return BUSY_RETRY.get(i).copied();
        }
        let any = |is: fn(&Release) -> bool| self.load.data.as_ref().is_some_and(|a| a.releases.iter().any(is));
        self.load.retry().or(match watched {
            true if !self.sent.is_empty() || any(Release::moving) => Some(10),
            // Lidarr may look for a release for months.
            true if any(Release::searched_for) => Some(60),
            _ => None,
        })
    }
}

impl Eva {
    /// Opens an artist in `page`'s place.
    pub fn open_artist(&mut self, page: Page, mbid: &str, name: &str) {
        self.views.insert(page, View::of(mbid, name));
        // What was asked for already, and whether asking gets it at once.
        self.read_own_requests();
        self.artist_opened(page);
    }

    pub fn artist_opened(&mut self, page: Page) {
        let Some(mbid) = self.views.get(&page).map(|v| v.mbid.clone()) else { return };
        self.ask(Job::Artist(mbid.clone()), HttpMethod::Get, &format!("/catalog/artists/{mbid}"), None);
    }

    pub fn artist_page(&self, view: &View, back: &str) -> Vec<Node> {
        let w = self.words();
        let mut page = vec![button("back", back)];
        page.extend(view.load.page(w, &fill(w.loading_artist, &view.name), |a| {
            let about = [a.kind.as_deref(), a.area.as_deref(), a.begin.as_deref().and_then(|b| b.get(..4)), a.disambiguation.as_deref()];
            let about = about.into_iter().flatten().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ");
            let mut page = vec![section(view.name(), about, self.whole(view, a))];
            let mut kinds: [(&str, Vec<&Release>); 4] = [(w.albums, vec![]), (w.eps, vec![]), (w.singles, vec![]), (w.others, vec![])];
            for r in &a.releases {
                let plain = r.secondary_types.as_ref().is_none_or(Vec::is_empty);
                let i = match r.kind.as_deref() {
                    Some("Album") if plain => 0,
                    Some("EP") if plain => 1,
                    Some("Single") if plain => 2,
                    _ => 3,
                };
                kinds[i].1.push(r);
            }
            let most = if view.all { MOST } else { SHOWN };
            let hidden: usize = kinds.iter().map(|(_, l)| l.len().saturating_sub(most)).sum();
            for (title, mut releases) in kinds.into_iter().filter(|(_, l)| !l.is_empty()) {
                releases.sort_by(|a, b| b.first_release_date.cmp(&a.first_release_date));
                page.push(section(title, "", releases.into_iter().take(most).map(|r| self.release(view, a, r)).collect()));
            }
            if hidden > 0 && !view.all {
                page.push(button("show-all", fill(w.show_all, hidden)));
            }
            page
        }));
        page
    }

    /// Under the artist's name: all of it to ask for, or where that stands.
    fn whole(&self, view: &View, a: &Artist) -> Vec<Node> {
        let w = self.words();
        let mut nodes: Vec<Node> = a.notice.iter().map(|n| toned(n, Tone::Attention)).collect();
        let missing = a.releases.iter().filter(|r| r.missing()).count();
        if !a.fetch.available {
            nodes.push(toned(w.no_lidarr, Tone::Dim));
        } else if let Some(r) = self.requests.waiting(&view.mbid, None) {
            nodes.push(node(Body::Row {
                title: fill(w.everything_by, view.name()),
                line: String::new(),
                tone: Tone::Plain,
                status: w.waiting.into(),
                buttons: vec![row_button(format!("withdraw:{}", r.id), w.withdraw)],
            }));
        } else if view.sent.contains("") {
            nodes.push(toned(w.all_sent, Tone::Dim));
        } else if view.confirming {
            nodes.push(text(fill(if self.requests.admin() { w.really_get_all } else { w.really_request_all }, missing)));
            nodes.push(Node { id: Some("all-yes".into()), body: Body::Button { label: fill(w.yes_all, missing), primary: true } });
            nodes.push(button("all-no", w.no));
        } else if missing > 0 {
            nodes.push(button("all", if self.requests.admin() { w.get_all } else { w.request_all }));
        }
        nodes
    }

    fn release(&self, view: &View, a: &Artist, r: &Release) -> Node {
        let w = self.words();
        let line = [Some(r.year().to_string()), r.secondary_types.as_ref().map(|s| s.join(", ")), r.dl.filter(|_| r.state.as_deref() == Some("downloading")).map(percent)];
        let line = line.into_iter().flatten().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ");
        let mut status = r.status(w);
        let mut buttons = vec![];
        if r.missing() && a.fetch.available {
            let asking = self.jobs_has(&Job::Get { artist: view.mbid.clone(), release: Some(r.mbid.clone()) });
            if asking || view.sent.contains("") || view.sent.contains(&r.mbid) {
                status = if asking { w.sending } else { w.sent };
            } else if let Some(open) = self.requests.waiting(&view.mbid, Some(&r.mbid)) {
                status = w.waiting;
                buttons.push(row_button(format!("withdraw:{}", open.id), w.withdraw));
            } else if self.requests.waiting(&view.mbid, None).is_some() {
                status = w.waiting;
            } else {
                buttons.push(row_button(format!("get:{}", r.mbid), if self.requests.admin() { w.get } else { w.request }));
            }
        }
        node(Body::Row { title: r.title.clone().unwrap_or_else(|| "?".into()), line, tone: Tone::Plain, status: status.into(), buttons })
    }

    /// A press on the artist shown in `page`'s place.
    pub fn artist_pressed(&mut self, page: Page, id: &str) {
        let (what, rest) = id.split_once(':').unwrap_or((id, ""));
        let Some(view) = self.views.get_mut(&page) else { return };
        match what {
            "back" => {
                self.views.remove(&page);
            }
            "retry" => self.artist_opened(page),
            "show-all" => view.all = true,
            "all" => view.confirming = true,
            "all-no" => view.confirming = false,
            "all-yes" => {
                view.confirming = false;
                self.get(page, None);
            }
            "get" => self.get(page, Some(rest)),
            "withdraw" => self.requests_pressed(id),
            _ => {}
        }
    }

    /// Asks for a release, or for everything: Lidarr gets it at once for an admin; from anyone
    /// else it is a request for one to answer.
    fn get(&mut self, page: Page, release: Option<&str>) {
        let Some(view) = self.views.get(&page) else { return };
        let (artist, name) = (view.mbid.clone(), view.name().to_string());
        let body = match release {
            Some(r) => json!({"name": name, "release_group_mbid": r}),
            None => json!({"name": name, "whole_discography": true}),
        };
        self.ask(Job::Get { artist: artist.clone(), release: release.map(Into::into) }, HttpMethod::Post, &format!("/catalog/artists/{artist}/fetch"), Some(body));
    }

    pub fn get_answered(&mut self, artist: &str, release: Option<String>, answer: Answer) {
        #[derive(Deserialize)]
        struct Taken {
            status: String,
        }
        let w = self.words();
        let sent = matches!(&answer, Answer::Good { body, .. } if api::parse::<Taken>(body).is_some_and(|t| t.status == "sent"));
        self.say_outcome(answer, if sent { w.sent_to_lidarr } else { w.request_made });
        for view in self.views.values_mut().filter(|v| sent && v.mbid == artist) {
            view.sent.insert(release.clone().unwrap_or_default());
        }
        self.read_own_requests();
    }

    pub fn artist_answered(&mut self, mbid: &str, answer: Answer) {
        let w = self.words();
        for view in self.views.values_mut().filter(|v| v.mbid == mbid) {
            let before = view.load.data.take();
            view.load.answered(answer.clone(), w);
            let cut_short = view.load.data.as_ref().is_some_and(Artist::cut_short);
            view.cut_short = if cut_short { view.cut_short + 1 } else { 0 };
            // What was read before stays when nothing came, or nothing but a notice.
            match before {
                Some(before) if cut_short && !before.releases.is_empty() => {
                    let notice = view.load.data.take().and_then(|a| a.notice);
                    view.load.data = Some(Artist { notice, ..before });
                }
                before => view.load.data = view.load.data.take().or(before),
            }
            if cut_short {
                continue;
            }
            // Lidarr has taken up what was sent once it has a word for it.
            if let Some(a) = &view.load.data {
                let taken = |r: &Release| r.state.is_some() && !r.missing();
                view.sent.retain(|s| if s.is_empty() { a.releases.iter().any(Release::missing) } else { !a.releases.iter().any(|r| r.mbid == *s && taken(r)) });
            }
        }
    }
}
