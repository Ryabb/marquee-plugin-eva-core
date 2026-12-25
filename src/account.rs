//! The eva-core page: whether the server is eva-core, signing in to it, and out.

use marquee_plugin::HttpMethod;
use marquee_plugin::ui::{Body, Node, Tone, button};
use serde_json::json;

use crate::api::{self, Answer, Login, Session, Setup};
use crate::nodes::{busy, field, node, notice, row_button, section, toned};
use crate::words::fill;
use crate::{Eva, Job};

/// What the server said it is.
#[derive(Debug, Default, PartialEq)]
enum Core {
    #[default]
    Unknown,
    Away,
    NotEva,
    NeedsSetup,
    /// eva-core, of this version.
    Ready(String),
}

#[derive(Debug, Default)]
pub struct Account {
    core: Core,
    /// The name to sign in with, once Enter was pressed on it: a field tells no one else what it
    /// holds, so the password is asked for after it.
    user: Option<String>,
    signing_in: bool,
    /// Why there is no session, over the fields.
    problem: Option<String>,
}

impl Account {
    /// Nothing answered: it may be back in a moment.
    pub fn away(&self) -> bool {
        self.core == Core::Away
    }

    /// The sign-in is shown again, with the reason it is needed.
    pub fn signed_out(&mut self, user: Option<String>, why: &str) {
        self.user = user;
        self.problem = Some(why.into());
        self.signing_in = false;
    }
}

impl Eva {
    pub fn account_page(&self) -> Vec<Node> {
        let w = self.words();
        let Some(server) = &self.server else {
            return vec![notice(w.no_server, w.no_server_text, Tone::Plain, None)];
        };
        let retry = Some(row_button("retry", w.retry));
        let a = &self.account;
        match (&a.core, &self.session) {
            (Core::Unknown, _) => vec![busy(w.looking)],
            (Core::Away, _) => vec![notice(w.away, w.away_text, Tone::Attention, retry)],
            (Core::NotEva, _) => vec![notice(w.not_eva, fill(w.not_eva_text, server.host()), Tone::Attention, retry)],
            (Core::NeedsSetup, _) => vec![notice(w.needs_setup, w.needs_setup_text, Tone::Attention, retry)],
            (Core::Ready(version), Some(session)) => vec![
                node(Body::Row {
                    title: fill(w.signed_in, &session.user),
                    line: format!("{} · {}", fill(w.version, version), server.host()),
                    tone: Tone::Plain,
                    status: if self.requests.admin() { w.admin.into() } else { String::new() },
                    buttons: vec![row_button("sign-out", w.sign_out)],
                }),
            ],
            (Core::Ready(_), None) if a.signing_in => vec![busy(w.signing_in)],
            (Core::Ready(_), None) => {
                let mut form = Vec::new();
                if let Some(why) = &a.problem {
                    form.push(toned(why, Tone::Attention));
                }
                match &a.user {
                    None => form.push(field("user", w.user, "", w.user_hint, false)),
                    Some(user) => {
                        form.push(field("password", fill(w.password, user), "", w.password_hint, true));
                        if server.url.starts_with("http://") {
                            form.push(toned(w.plain_http, Tone::Dim));
                        }
                        form.push(button("other-user", w.other_user));
                    }
                }
                vec![section(w.sign_in, fill(w.sign_in_note, server.host()), form)]
            }
        }
    }

    pub fn account_opened(&mut self) {
        self.ask(Job::Setup, HttpMethod::Get, "/setup/status", None);
        // Says whether the session still holds, and whether it is an admin's.
        if self.session.is_some() {
            self.read_own_requests();
        }
    }

    pub fn account_pressed(&mut self, id: &str) {
        match id {
            "retry" => {
                self.account.core = Core::Unknown;
                self.account_opened();
            }
            "other-user" => {
                self.account.user = None;
                self.account.problem = None;
            }
            "sign-out" => {
                let user = self.session.as_ref().map(|s| s.user.clone());
                self.ask(Job::Logout, HttpMethod::Post, "/auth/logout", Some(json!({})));
                self.end_session();
                Session::forget();
                self.account = Account { core: std::mem::take(&mut self.account.core), user, ..Account::default() };
                self.show_all();
            }
            _ => {}
        }
    }

    pub fn account_submitted(&mut self, id: &str, value: &str) {
        match (id, self.account.user.clone()) {
            ("user", _) if !value.is_empty() => {
                self.account.user = Some(value.into());
                self.account.problem = None;
            }
            ("password", Some(user)) if !value.is_empty() => {
                self.account.signing_in = true;
                self.account.problem = None;
                self.ask(Job::Login, HttpMethod::Post, "/auth/login", Some(json!({"username": user, "password": value})));
            }
            _ => {}
        }
    }

    pub fn setup_answered(&mut self, answer: Answer) {
        self.account.core = match answer {
            Answer::Good { body, .. } => match api::parse::<Setup>(&body) {
                Some(s) if s.needs_setup => Core::NeedsSetup,
                Some(s) => Core::Ready(s.version),
                None => Core::NotEva,
            },
            Answer::Away => Core::Away,
            _ => Core::NotEva,
        };
    }

    pub fn login_answered(&mut self, answer: Answer) {
        let w = self.words();
        self.account.signing_in = false;
        let problem = match answer {
            Answer::Good { body, cookie } => match (api::parse::<Login>(&body), cookie, &self.server) {
                (Some(login), Some(cookie), Some(server)) => {
                    let session = Session { server: server.url.clone(), cookie, user: login.username };
                    if !session.save() {
                        self.notify(w.not_kept);
                    }
                    self.session = Some(session);
                    return self.read_own_requests();
                }
                (Some(_), None, _) => w.no_cookie.into(),
                _ => w.odd_answer.into(),
            },
            Answer::SignIn => w.wrong_password.into(),
            Answer::Wait(seconds) => fill(w.too_many, seconds),
            Answer::Conflict => {
                self.account.core = Core::NeedsSetup;
                return;
            }
            Answer::Away => format!("{}. {}", w.away, w.away_text),
            Answer::Busy => format!("{}. {}", w.busy, w.busy_text),
            Answer::Missing => w.odd_answer.into(),
            Answer::No(why) => why,
        };
        self.account.problem = Some(problem);
    }
}
