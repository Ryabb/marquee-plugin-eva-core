//! The Requests page: what you asked for and what became of it; for an admin, everyone's, to
//! approve or decline.

use marquee_plugin::HttpMethod;
use marquee_plugin::ui::{Body, Node, Tone, button};
use serde::Deserialize;
use serde_json::json;

use crate::api::Answer;
use crate::load::Load;
use crate::nodes::{field, node, notice, row_button, section, toned};
use crate::when::{ago, days_until};
use crate::words::{Words, fill};
use crate::{Eva, Job, Page};

/// Answered requests an admin is shown, of the 90 days eva-core gives.
const ANSWERED: usize = 20;

/// `GET /requests`: one's own, and what one may do.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Mine {
    pub admin: bool,
    /// It has a Lidarr, so there is something to ask.
    pub lidarr: bool,
    pub requests: Vec<Request>,
}

/// `GET /admin/requests`: those for the same thing are one, `by` all who asked.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Everyones {
    pub waiting: Vec<Request>,
    pub answered: Vec<Request>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Request {
    pub id: i64,
    pub artist_mbid: Option<String>,
    pub artist_name: Option<String>,
    /// None for everything by the artist, as its title is.
    pub release_mbid: Option<String>,
    pub release_title: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub year: Option<i64>,
    pub status: String,
    pub created_at: i64,
    pub answered_at: Option<i64>,
    pub reason: Option<String>,
    pub ask_again_at: Option<i64>,
    pub by: Vec<Asker>,
    pub answered_by: Option<String>,
    /// Why Lidarr did not take it when it was approved.
    pub error: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Asker {
    pub name: String,
}

#[derive(Default)]
pub struct Requests {
    mine: Load<Mine>,
    everyones: Load<Everyones>,
    /// The one being declined, its reason asked for under it.
    declining: Option<i64>,
}

impl Requests {
    pub fn admin(&self) -> bool {
        self.mine.data.as_ref().is_some_and(|m| m.admin)
    }

    /// One's own request waiting for a release, or, with none, for everything by its artist.
    pub fn waiting(&self, artist: &str, release: Option<&str>) -> Option<&Request> {
        let is = |r: &&Request| r.status == "pending" && r.artist_mbid.as_deref() == Some(artist) && r.release_mbid.as_deref() == release;
        self.mine.data.as_ref()?.requests.iter().find(is)
    }

    pub fn declining(&self) -> bool {
        self.declining.is_some()
    }

    pub fn retry(&self) -> Option<u64> {
        self.mine.retry().or(self.everyones.retry())
    }

    /// Something here may be answered, or asked for, at any time.
    pub fn may_change(&self) -> bool {
        self.admin() || self.mine.data.as_ref().is_some_and(|m| m.requests.iter().any(|r| r.status == "pending"))
    }
}

impl Request {
    /// What was asked for: the release, or everything by the artist.
    fn title(&self, w: &Words) -> String {
        let artist = self.artist_name.as_deref().unwrap_or("?");
        self.release_title.clone().unwrap_or_else(|| fill(w.everything_by, artist))
    }

    /// The line under it, `more` last.
    fn line(&self, more: String) -> String {
        let release = self.release_title.is_some();
        let parts = [
            self.artist_name.clone().filter(|_| release),
            self.kind.clone().filter(|_| release),
            self.year.filter(|_| release).map(|y| y.to_string()),
            Some(more),
        ];
        parts.into_iter().flatten().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
    }

    fn askers(&self) -> String {
        self.by.iter().map(|b| b.name.as_str()).collect::<Vec<_>>().join(", ")
    }
}

impl Eva {
    pub fn requests_page(&self) -> Vec<Node> {
        let w = self.words();
        self.requests.mine.page(w, w.loading_requests, |mine| {
            let mut page = Vec::new();
            if mine.admin {
                page.push(section(w.to_answer, "", self.to_answer()));
            }
            let now = marquee_plugin::now() / 1000;
            let rows: Vec<Node> = mine.requests.iter().map(|r| self.own_request(r, now)).collect();
            match (rows.is_empty(), mine.admin) {
                (false, _) => page.push(section(w.your_requests, "", rows)),
                (true, true) => {}
                (true, false) => page.push(notice(w.no_requests, if mine.lidarr { w.no_requests_text } else { w.no_lidarr }, Tone::Plain, None)),
            }
            if let Some(all) = self.requests.everyones.data.as_ref().filter(|a| mine.admin && !a.answered.is_empty()) {
                page.push(section(w.answered, "", all.answered.iter().take(ANSWERED).map(|r| answered(w, r, now)).collect()));
            }
            page
        })
    }

    fn own_request(&self, r: &Request, now: i64) -> Node {
        let w = self.words();
        let at = ago(w, now, r.answered_at.unwrap_or(r.created_at));
        let (status, line, buttons) = match r.status.as_str() {
            "pending" => (w.waiting, fill(w.asked, &at), if self.jobs_has(&Job::Withdraw(r.id)) { vec![] } else { vec![row_button(format!("withdraw:{}", r.id), w.withdraw)] }),
            "approved" => (w.approved, at, vec![]),
            "declined" => {
                let mut said = r.reason.clone().map_or(at.clone(), |why| format!("{at}: {why}"));
                if let Some(again) = r.ask_again_at.filter(|&t| t > now) {
                    said = format!("{said} · {}", fill(w.ask_again, days_until(now, again)));
                }
                (w.declined, said, vec![])
            }
            other => (other, at, vec![]),
        };
        node(Body::Row { title: r.title(w), line: r.line(line), tone: Tone::Plain, status: status.into(), buttons })
    }

    /// What waits for an admin, the reason's field under the one being declined.
    fn to_answer(&self) -> Vec<Node> {
        let w = self.words();
        self.requests.everyones.page(w, w.loading_requests, |all| {
            if all.waiting.is_empty() {
                return vec![toned(w.nothing_to_answer, Tone::Dim)];
            }
            let now = marquee_plugin::now() / 1000;
            let mut rows = Vec::new();
            for r in &all.waiting {
                let sending = self.jobs_has(&Job::Approve(r.id)) || self.jobs_has(&Job::Decline(r.id));
                let declining = self.requests.declining == Some(r.id);
                let asked = r.line(format!("{} · {}", r.askers(), ago(w, now, r.created_at)));
                rows.push(node(Body::Row {
                    title: r.title(w),
                    line: r.error.as_ref().map_or(asked.clone(), |e| format!("{asked} · {e}")),
                    tone: if r.error.is_some() { Tone::Attention } else { Tone::Plain },
                    status: if sending { w.sending.into() } else { String::new() },
                    buttons: match sending || declining {
                        true => vec![],
                        false => vec![row_button(format!("approve:{}", r.id), w.approve), row_button(format!("decline:{}", r.id), w.decline)],
                    },
                }));
                if declining {
                    rows.push(field("reason", fill(w.reason, r.title(w)), "", w.reason_hint, false));
                    rows.push(button("decline-plain", w.decline_plain));
                    rows.push(button("decline-not", w.decline_not));
                }
            }
            rows
        })
    }

    /// One's own requests, which say too whether one is an admin.
    pub fn read_own_requests(&mut self) {
        self.ask(Job::Requests, HttpMethod::Get, "/requests", None);
    }

    pub fn requests_opened(&mut self) {
        self.read_own_requests();
        if self.requests.admin() {
            self.ask(Job::Everyones, HttpMethod::Get, "/admin/requests", None);
        }
    }

    pub fn requests_pressed(&mut self, id: &str) {
        let (what, number) = id.split_once(':').unwrap_or((id, ""));
        let n = number.parse::<i64>().unwrap_or(0);
        match what {
            "retry" => self.requests_opened(),
            "withdraw" => self.ask(Job::Withdraw(n), HttpMethod::Delete, &format!("/requests/{n}"), None),
            // No rules with it: for a whole artist, that is everything.
            "approve" => self.ask(Job::Approve(n), HttpMethod::Post, &format!("/admin/requests/{n}/approve"), Some(json!({}))),
            "decline" => self.requests.declining = Some(n),
            "decline-plain" => self.decline(""),
            "decline-not" => self.requests.declining = None,
            _ => {}
        }
    }

    pub fn requests_submitted(&mut self, id: &str, value: &str) {
        if id == "reason" {
            self.decline(value);
        }
    }

    fn decline(&mut self, reason: &str) {
        if let Some(n) = self.requests.declining.take() {
            let reason: String = reason.chars().take(300).collect();
            self.ask(Job::Decline(n), HttpMethod::Post, &format!("/admin/requests/{n}/decline"), Some(json!({"reason": reason})));
        }
    }

    pub fn requests_answered(&mut self, answer: Answer) {
        let w = self.words();
        let was_admin = self.requests.admin();
        self.requests.mine.answered(answer, w);
        // The first time it is known; after that both are asked for together.
        if self.requests.admin() && !was_admin && self.open == Some(Page::Requests) {
            self.ask(Job::Everyones, HttpMethod::Get, "/admin/requests", None);
        }
    }

    pub fn everyones_answered(&mut self, answer: Answer) {
        let w = self.words();
        self.requests.everyones.answered(answer, w);
        let waits = |n| self.requests.everyones.data.as_ref().is_some_and(|a| a.waiting.iter().any(|r| r.id == n));
        if self.requests.declining.is_some_and(|n| !waits(n)) {
            self.requests.declining = None;
        }
    }

    /// A withdrawal or an admin's answer went through, or not; the lists say what is so now.
    pub fn request_changed(&mut self, answer: Answer, done: &str) {
        self.say_outcome(answer, done);
        if self.open == Some(Page::Requests) { self.requests_opened() } else { self.read_own_requests() }
    }
}

/// An answered request, as an admin sees it.
fn answered(w: &Words, r: &Request, now: i64) -> Node {
    let at = ago(w, now, r.answered_at.unwrap_or(r.created_at));
    let by = r.answered_by.as_ref().map(|b| fill(w.answered_by, b)).unwrap_or_default();
    let mut line = r.line([r.askers(), by, at].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · "));
    if let Some(why) = &r.reason {
        line = format!("{line}: {why}");
    }
    let status = if r.status == "declined" { w.declined } else { w.approved };
    node(Body::Row { title: r.title(w), line, tone: Tone::Plain, status: status.into(), buttons: vec![] })
}
