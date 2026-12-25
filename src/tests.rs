//! The plugin as the app drives it: events in, actions out, eva-core's answers given by hand.

use marquee_plugin::ui::Body;
use marquee_plugin::{HttpRequest, storage};
use serde_json::json;

use super::*;

const SERVER: &str = "http://music.example:4600";

/// The plugin, with what its pages show and the requests it has out.
#[derive(Default)]
struct App {
    eva: Eva,
    pages: BTreeMap<String, Vec<Node>>,
    out: Vec<HttpRequest>,
    said: Vec<String>,
}

impl App {
    fn new() -> App {
        let mut app = App::default();
        app.send(Event::Started { api: 1 });
        app
    }

    /// Signed in to Marquee Player at `SERVER`, and with a session kept from before.
    fn signed_in() -> App {
        assert!(Session { server: SERVER.into(), cookie: "c1".into(), user: "sam".into() }.save());
        let mut app = App::new();
        app.server(Some(SERVER));
        app
    }

    fn send(&mut self, event: Event) {
        for action in self.eva.event(event) {
            match action {
                Action::Http(r) => self.out.push(r),
                Action::ShowPage { page, mut children } => {
                    drawable(&mut children);
                    self.pages.insert(page, children);
                }
                Action::Notify { text } => self.said.push(text),
                _ => {}
            }
        }
    }

    fn server(&mut self, url: Option<&str>) {
        self.send(Event::ServerChanged { server: url.map(|u| ServerInfo { kind: "subsonic".into(), url: Some(u.into()) }) });
    }

    fn open(&mut self, page: &str) {
        self.send(Event::PageOpened { page: page.into() });
    }

    fn press(&mut self, page: &str, id: &str) {
        assert!(self.json(page).contains(&format!("\"id\":\"{id}\"")), "{id} is not on {page}: {}", self.json(page));
        self.send(Event::Pressed { page: page.into(), id: id.into() });
    }

    fn enter(&mut self, page: &str, id: &str, value: &str) {
        self.send(Event::Submitted { page: page.into(), id: id.into(), value: value.into() });
    }

    /// Answers the oldest request to `path`, which must be out.
    fn answer(&mut self, path: &str, status: u16, body: Value) -> HttpRequest {
        self.answer_with(path, status, &[], &body.to_string())
    }

    fn answer_with(&mut self, path: &str, status: u16, headers: &[(&str, &str)], body: &str) -> HttpRequest {
        let headers = headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        self.done(path, HttpResult::Ok { status, headers, body: body.into() })
    }

    fn away(&mut self, path: &str) {
        self.done(path, HttpResult::Failed { why: "no connection".into() });
    }

    fn done(&mut self, path: &str, result: HttpResult) -> HttpRequest {
        let url = format!("{SERVER}/api/v1{path}");
        let i = self.out.iter().position(|r| r.url == url).unwrap_or_else(|| panic!("{path} was not asked: {:?}", self.out));
        let request = self.out.remove(i);
        self.send(Event::HttpDone { id: request.id.clone(), result });
        request
    }

    fn json(&self, page: &str) -> String {
        serde_json::to_string(&self.pages[page]).unwrap()
    }

    fn shows(&self, page: &str, text: &str) -> bool {
        self.json(page).contains(text)
    }
}

/// What the app would refuse to draw is a failure here.
fn drawable(nodes: &mut [Node]) {
    for n in nodes {
        assert!(n.id.as_deref().is_none_or(marquee_plugin::valid_key), "{:?}", n.id);
        match &mut n.body {
            Body::Section { children, .. } => drawable(children),
            Body::Row { buttons, .. } => assert!(buttons.len() <= marquee_plugin::ui::MAX_ROW_BUTTONS && buttons.iter().all(|b| marquee_plugin::valid_key(&b.id))),
            _ => {}
        }
    }
}

fn status() -> Value {
    json!({"needs_setup": false, "setup_code": false, "rest": true, "version": "2.23.2"})
}

#[test]
fn a_sign_in_keeps_the_cookie_and_never_the_password() {
    let mut app = App::new();
    assert!(app.shows("account", "Sign in to your server first"));
    app.server(Some("http://music.example:4600/"));
    app.open("account");
    let asked = app.answer("/setup/status", 200, status());
    assert!(!asked.headers.contains_key("Cookie"));
    app.enter("account", "user", " sam ");
    assert!(app.shows("account", "Password for sam") && app.shows("account", "not encrypted"));
    app.enter("account", "password", "hunter2");
    let set = [("set-cookie", "eva_session=c0ffee; HttpOnly; Path=/")];
    let asked = app.answer_with("/auth/login", 200, &set, r#"{"user_id":"u1","username":"sam","is_admin":true}"#);
    assert_eq!(serde_json::from_str::<Value>(asked.body.as_deref().unwrap()).unwrap(), json!({"username": "sam", "password": "hunter2"}));
    assert!(app.shows("account", "Signed in as sam") && app.shows("account", "Admin"));
    let kept = storage::get("session").unwrap();
    assert!(kept.contains("c0ffee") && !kept.contains("hunter2"));
    assert!(!app.json("account").contains("hunter2"));
}

#[test]
fn a_refused_sign_in_says_why() {
    let mut app = App::new();
    app.server(Some(SERVER));
    app.open("account");
    app.answer("/setup/status", 200, status());
    app.enter("account", "user", "sam");
    let mut attempt = |status, headers: &[(&str, &str)], says: &str| {
        app.enter("account", "password", "wrong");
        app.answer_with("/auth/login", status, headers, r#"{"error":"a reason"}"#);
        assert!(app.shows("account", says), "{status}: {}", app.json("account"));
    };
    attempt(401, &[], "did not accept");
    attempt(429, &[("retry-after", "30")], "Try again in 30 seconds");
    attempt(502, &[], "a reason");
    attempt(200, &[], "could not be read");
    attempt(409, &[], "not set up yet");
    assert_eq!(storage::get("session"), None);
}

#[test]
fn a_server_that_is_not_eva_core_or_is_away_is_said_to_be() {
    let mut app = App::new();
    app.server(Some(SERVER));
    app.open("account");
    app.answer_with("/setup/status", 200, &[], "<html>Navidrome</html>");
    assert!(app.shows("account", "not eva-core") && app.shows("account", "music.example:4600"));
    app.press("account", "retry");
    app.away("/setup/status");
    assert!(app.shows("account", "is not answering"));
    app.press("account", "retry");
    app.answer("/setup/status", 200, json!({"needs_setup": true, "version": "2.23.2"}));
    assert!(app.shows("account", "not set up yet"));
}

#[test]
fn a_session_stays_with_its_server() {
    let mut app = App::signed_in();
    app.open("account");
    assert_eq!(app.answer("/setup/status", 200, status()).headers["Cookie"], "eva_session=c1");
    assert!(app.shows("account", "Signed in as sam"));
    app.server(Some("http://other.example"));
    assert_eq!((app.eva.session.is_none(), storage::get("session")), (true, None));
}

#[test]
fn signing_out_ends_the_session_there_and_here() {
    let mut app = App::signed_in();
    app.open("account");
    app.answer("/setup/status", 200, status());
    app.press("account", "sign-out");
    assert_eq!(app.answer("/auth/logout", 200, json!({})).headers["Cookie"], "eva_session=c1");
    assert_eq!(storage::get("session"), None);
    assert!(app.shows("account", "Password for sam"));
}
