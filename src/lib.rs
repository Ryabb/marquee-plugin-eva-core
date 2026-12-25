//! A Marquee Player plugin for eva-core (README.md). The app sends one event at a time and
//! [`Eva`] answers with what to do: ask eva-core something ([`api`]), show a page again.
//! Each page is a module of its own, holding what it knows, how it looks and what its presses do.

mod account;
mod api;
mod artist;
mod discover;
mod downloads;
mod load;
mod nodes;
mod requests;
mod search;
mod when;
mod words;

use std::collections::BTreeMap;

use marquee_plugin::ui::{Node, Tone};
use marquee_plugin::{Action, Event, HttpMethod, HttpResult, Plugin, ServerInfo, notify, show_page};
use serde_json::Value;

use account::Account;
use api::{Answer, Session};
use artist::View;
use discover::Picks;
use load::Load;
use nodes::notice;
use requests::Requests;
use search::Search;
use words::{Words, words};

/// How long a page is taken to be still looked at after it was last opened or used, in ms: the
/// app does not say when it is left.
const WATCHED: i64 = 10 * 60 * 1000;

/// The pages of plugin.toml, and the plugin's section of the app's Search, which is used as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Page {
    Account,
    Discover,
    Requests,
    Downloads,
    Search,
}

impl Page {
    const ALL: [Page; 5] = [Page::Account, Page::Discover, Page::Requests, Page::Downloads, Page::Search];

    fn id(self) -> &'static str {
        match self {
            Page::Account => "account",
            Page::Discover => "discover",
            Page::Requests => "requests",
            Page::Downloads => "downloads",
            Page::Search => plugin_api::SEARCH,
        }
    }

    fn of(id: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|p| p.id() == id)
    }
}

/// What a request was for, kept until its answer comes.
#[derive(Clone, Debug, PartialEq)]
enum Job {
    Setup,
    Login,
    Logout,
    Requests,
    /// An admin's list of them.
    Everyones,
    Withdraw(i64),
    Approve(i64),
    Decline(i64),
    Downloads,
    SearchAgain(i64),
    Discover,
    /// New picks.
    Refresh,
    Search(String),
    Artist(String),
    /// A release of an artist's, or everything.
    Get { artist: String, release: Option<String> },
}

/// The server Marquee Player is signed in to, taken to be eva-core until it answers otherwise.
#[derive(Clone, Debug, PartialEq)]
struct Server {
    /// Its address, without a slash at the end.
    url: String,
}

impl Server {
    fn of(info: ServerInfo) -> Option<Server> {
        let url = info.url.filter(|_| info.kind == "subsonic")?;
        Some(Server { url: url.trim_end_matches('/').to_string() })
    }

    /// As shown: the address without its scheme.
    fn host(&self) -> &str {
        self.url.split_once("://").map_or(&self.url, |(_, h)| h)
    }
}

#[derive(Default)]
struct Eva {
    language: String,
    server: Option<Server>,
    session: Option<Session>,
    account: Account,
    requests: Requests,
    downloads: Load<downloads::List>,
    picks: Load<Picks>,
    search: Search,
    /// The artist open in a page's place.
    views: BTreeMap<Page, View>,
    /// The page last opened, and when it was last opened or used.
    open: Option<Page>,
    used: i64,
    /// Requests out, by ID. One forgotten here (a sign-out) has its answer left unread.
    jobs: BTreeMap<String, Job>,
    asked: u64,
    /// What each page shows: the same again is not sent, so what is being typed stays.
    shown: BTreeMap<Page, Vec<Node>>,
    /// The reply to the event being answered.
    out: Vec<Action>,
}

impl Eva {
    fn words(&self) -> &'static Words {
        words(&self.language)
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.out.push(notify(text));
    }

    /// Asks eva-core, unless the same is already asked and not answered yet.
    fn ask(&mut self, job: Job, method: HttpMethod, path: &str, body: Option<Value>) {
        let Some(server) = &self.server else { return };
        if self.jobs_has(&job) {
            return;
        }
        self.asked += 1;
        let id = format!("r{}", self.asked);
        self.out.push(Action::Http(api::request(id.clone(), method, &server.url, path, self.session.as_ref(), body)));
        self.jobs.insert(id, job);
    }

    fn jobs_has(&self, job: &Job) -> bool {
        self.jobs.values().any(|j| j == job)
    }

    /// Says how something asked for went: `done`, or why not.
    fn say_outcome(&mut self, answer: Answer, done: &str) {
        let w = self.words();
        self.notify(match answer {
            Answer::Good { .. } => done.to_string(),
            Answer::Away => format!("{}. {}", w.away, w.away_text),
            Answer::Busy => format!("{}. {}", w.busy, w.busy_text),
            Answer::Missing => w.gone.into(),
            Answer::No(why) => why,
            _ => w.failed.into(),
        });
    }

    fn show(&mut self, page: Page) {
        let w = self.words();
        let nodes = match page {
            Page::Account => self.account_page(),
            Page::Search => self.search_section(),
            _ if self.session.is_none() => vec![notice(w.signed_out, w.signed_out_text, Tone::Plain, None)],
            Page::Requests => self.requests_page(),
            Page::Downloads => self.downloads_page(),
            Page::Discover => self.discover_page(),
        };
        // Nothing shown yet is the same as an empty section of Search.
        if self.shown.get(&page).map_or(&[][..], Vec::as_slice) != nodes {
            self.out.push(match page {
                Page::Search => Action::ShowSearch { query: self.search.query.clone(), children: nodes.clone() },
                _ => show_page(page.id(), nodes.clone()),
            });
            self.shown.insert(page, nodes);
        }
    }

    fn show_all(&mut self) {
        Page::ALL.into_iter().for_each(|p| self.show(p));
    }

    /// Reads again what the page shows.
    fn look(&mut self, page: Page) {
        match page {
            Page::Account => self.account_opened(),
            _ if self.session.is_none() => {}
            Page::Requests => self.requests_opened(),
            Page::Downloads => self.downloads_opened(),
            Page::Search => self.search_opened(),
            Page::Discover => self.discover_opened(),
        }
        self.show(page);
    }

    /// One of its pages was opened, or something on it used.
    fn used(&mut self, page: Page) {
        self.open = Some(page);
        self.used = marquee_plugin::now();
    }

    /// Sets the one timer for when the open page is worth reading again, if it is.
    fn pace(&mut self) {
        let watched = marquee_plugin::now() - self.used < WATCHED;
        let after = match self.open {
            Some(Page::Account) => (self.account.away() && watched).then_some(5),
            _ if self.session.is_none() => None,
            Some(Page::Requests) => self.requests.retry().or((self.requests.may_change() && watched).then_some(60)),
            Some(Page::Downloads) => self.downloads.retry().or(match (self.downloads.moving(), watched) {
                (true, true) => Some(5),
                // Slowly on, so a page left open is not far behind, until nothing moves.
                (true, false) => Some(60),
                (false, true) if self.downloads.searching() => Some(30),
                _ => None,
            }),
            Some(page) if self.views.contains_key(&page) => {
                let view = &self.views[&page];
                view.load.retry().or((view.moving() && watched).then_some(10))
            }
            Some(Page::Search) => self.search.load.retry(),
            Some(Page::Discover) => self.picks.retry().or((self.picks.building() && watched).then_some(3)),
            None => None,
        };
        let id = "look".to_string();
        self.out.push(match after {
            Some(seconds) => Action::SetTimer { id, after: seconds * 1000, every: None },
            None => Action::CancelTimer { id },
        });
    }

    fn pressed(&mut self, page: Page, id: &str) {
        match page {
            Page::Account => self.account_pressed(id),
            Page::Requests => self.requests_pressed(id),
            Page::Downloads => self.downloads_pressed(id),
            Page::Search => self.search_pressed(id),
            Page::Discover => self.discover_pressed(id),
        }
        self.show(page);
    }

    fn submitted(&mut self, page: Page, id: &str, value: &str) {
        match page {
            Page::Account => self.account_submitted(id, value),
            Page::Requests => self.requests_submitted(id, value),
            Page::Discover | Page::Downloads | Page::Search => {}
        }
        self.show(page);
    }

    fn answered(&mut self, id: &str, result: HttpResult) {
        let Some(job) = self.jobs.remove(id) else { return };
        let answer = api::read(result);
        if answer == Answer::SignIn && !matches!(job, Job::Setup | Job::Login | Job::Logout) {
            return self.session_over();
        }
        let w = self.words();
        match job {
            Job::Setup => self.setup_answered(answer),
            Job::Login => self.login_answered(answer),
            Job::Logout => {}
            Job::Requests => self.requests_answered(answer),
            Job::Everyones => self.everyones_answered(answer),
            Job::Withdraw(_) => self.request_changed(answer, w.withdrawn),
            Job::Approve(_) => self.request_changed(answer, w.approve_done),
            Job::Decline(_) => self.request_changed(answer, w.decline_done),
            Job::Downloads => self.downloads.answered(answer, w),
            Job::SearchAgain(_) => self.search_again_answered(answer),
            Job::Discover => self.picks.answered(answer, w),
            Job::Refresh => self.refresh_answered(answer),
            Job::Search(query) => self.search_answered(&query, answer),
            Job::Artist(mbid) => self.artist_answered(&mbid, answer),
            Job::Get { artist, release } => self.get_answered(&artist, release, answer),
        }
        for page in Page::ALL {
            // Shown again, the reason being typed would be gone.
            if page != Page::Requests || !self.requests.declining() {
                self.show(page);
            }
        }
    }

    /// Signed in to a server, to another, or out. A session belongs to the address that gave it,
    /// so it is let go with that address.
    fn server_changed(&mut self, server: Option<Server>) {
        if server == self.server {
            return;
        }
        self.end_session();
        self.account = Account::default();
        self.session = server.as_ref().and_then(|s| Session::load().filter(|kept| kept.server == s.url));
        if self.session.is_none() {
            Session::forget();
        }
        self.server = server;
        self.show_all();
    }

    /// eva-core no longer takes the cookie: a sign-out elsewhere, or a changed password.
    fn session_over(&mut self) {
        let user = self.session.take().map(|s| s.user);
        self.end_session();
        Session::forget();
        let over = self.words().session_over;
        self.account.signed_out(user, over);
        self.notify(over);
        self.show_all();
    }

    /// Lets go of all that a session gave, and of answers still to come for it.
    fn end_session(&mut self) {
        self.session = None;
        self.jobs.clear();
        self.requests = Requests::default();
        self.downloads = Load::default();
        self.picks = Load::default();
        self.search.load = Load::default();
        self.views.clear();
    }
}

impl Plugin for Eva {
    fn event(&mut self, event: Event) -> Vec<Action> {
        let paced = matches!(event, Event::PageOpened { .. } | Event::Pressed { .. } | Event::Submitted { .. } | Event::Searched { .. } | Event::HttpDone { .. });
        match event {
            Event::Started { .. } => self.show_all(),
            Event::LanguageChanged { language } => {
                self.language = language;
                self.show_all();
            }
            Event::ServerChanged { server } => self.server_changed(server.and_then(Server::of)),
            Event::PageOpened { page } => {
                if let Some(p) = Page::of(&page) {
                    self.used(p);
                    self.look(p);
                }
            }
            Event::Pressed { page, id } => {
                if let Some(p) = Page::of(&page) {
                    self.used(p);
                    self.pressed(p, &id);
                }
            }
            Event::Submitted { page, id, value } => {
                if let Some(p) = Page::of(&page) {
                    self.used(p);
                    self.submitted(p, &id, value.trim());
                }
            }
            Event::Searched { query } => {
                // The app has taken the section away with the search it was for.
                self.shown.insert(Page::Search, vec![]);
                self.used(Page::Search);
                self.searched(query);
            }
            Event::Timer { .. } => {
                if let Some(p) = self.open {
                    self.look(p);
                }
            }
            Event::HttpDone { id, result } => self.answered(&id, result),
            Event::Refused { action, why } => marquee_plugin::warn(&format!("{action} was refused: {why}")),
            _ => {}
        }
        if paced {
            self.pace();
        }
        std::mem::take(&mut self.out)
    }
}

marquee_plugin::export!(Eva);

#[cfg(test)]
mod tests;
