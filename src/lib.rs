//! A Marquee Player plugin for eva-core (README.md). The app sends one event at a time and
//! [`Eva`] answers with what to do: ask eva-core something ([`api`]), show a page again.
//! Each page is a module of its own, holding what it knows, how it looks and what its presses do.

mod account;
mod api;
mod nodes;
mod words;

use std::collections::BTreeMap;

use marquee_plugin::ui::Node;
use marquee_plugin::{Action, Event, HttpMethod, HttpResult, Plugin, ServerInfo, notify, show_page};
use serde_json::Value;

use account::Account;
use api::{Answer, Session};
use words::{Words, words};

/// The pages of plugin.toml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Page {
    Account,
}

impl Page {
    const ALL: [Page; 1] = [Page::Account];

    fn id(self) -> &'static str {
        match self {
            Page::Account => "account",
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
        if self.jobs.values().any(|j| *j == job) {
            return;
        }
        self.asked += 1;
        let id = format!("r{}", self.asked);
        self.out.push(Action::Http(api::request(id.clone(), method, &server.url, path, self.session.as_ref(), body)));
        self.jobs.insert(id, job);
    }

    fn show(&mut self, page: Page) {
        let nodes = match page {
            Page::Account => self.account_page(),
        };
        if self.shown.get(&page) != Some(&nodes) {
            self.out.push(show_page(page.id(), nodes.clone()));
            self.shown.insert(page, nodes);
        }
    }

    fn show_all(&mut self) {
        Page::ALL.into_iter().for_each(|p| self.show(p));
    }

    fn opened(&mut self, page: Page) {
        match page {
            Page::Account => self.account_opened(),
        }
        self.show(page);
    }

    fn pressed(&mut self, page: Page, id: &str) {
        match page {
            Page::Account => self.account_pressed(id),
        }
        self.show(page);
    }

    fn submitted(&mut self, page: Page, id: &str, value: &str) {
        match page {
            Page::Account => self.account_submitted(id, value),
        }
        self.show(page);
    }

    fn answered(&mut self, id: &str, result: HttpResult) {
        let Some(job) = self.jobs.remove(id) else { return };
        let answer = api::read(result);
        if answer == Answer::SignIn && !matches!(job, Job::Setup | Job::Login | Job::Logout) {
            return self.session_over();
        }
        match job {
            Job::Setup => self.setup_answered(answer),
            Job::Login => self.login_answered(answer),
            Job::Logout => {}
        }
        self.show_all();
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
    }
}

impl Plugin for Eva {
    fn event(&mut self, event: Event) -> Vec<Action> {
        match event {
            Event::Started { .. } => self.show_all(),
            Event::LanguageChanged { language } => {
                self.language = language;
                self.show_all();
            }
            Event::ServerChanged { server } => self.server_changed(server.and_then(Server::of)),
            Event::PageOpened { page } => {
                if let Some(p) = Page::of(&page) {
                    self.opened(p);
                }
            }
            Event::Pressed { page, id } => {
                if let Some(p) = Page::of(&page) {
                    self.pressed(p, &id);
                }
            }
            Event::Submitted { page, id, value } => {
                if let Some(p) = Page::of(&page) {
                    self.submitted(p, &id, value.trim());
                }
            }
            Event::HttpDone { id, result } => self.answered(&id, result),
            Event::Refused { action, why } => marquee_plugin::warn(&format!("{action} was refused: {why}")),
            _ => {}
        }
        std::mem::take(&mut self.out)
    }
}

marquee_plugin::export!(Eva);

#[cfg(test)]
mod tests;
