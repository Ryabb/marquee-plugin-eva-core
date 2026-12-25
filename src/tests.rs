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
    query: String,
    /// When it asked to be woken, in seconds.
    timer: Option<u64>,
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
                Action::ShowSearch { query, mut children } => {
                    assert_eq!(query, self.query, "the app drops one for another search");
                    drawable(&mut children);
                    self.pages.insert("$search".into(), children);
                }
                Action::Notify { text } => self.said.push(text),
                Action::SetTimer { after, .. } => self.timer = Some(after / 1000),
                Action::CancelTimer { .. } => self.timer = None,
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

    /// The app takes the section away with each new search.
    fn search(&mut self, query: &str) {
        self.query = query.into();
        self.pages.insert("$search".into(), vec![]);
        self.send(Event::Searched { query: query.into() });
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
    app.answer("/requests", 200, json!({"admin": true, "lidarr": true, "requests": []}));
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
    assert!(app.shows("requests", "Not signed in"));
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

fn request(id: i64, title: Option<&str>, status: &str, more: Value) -> Value {
    let now = marquee_plugin::now() / 1000;
    let mut r = json!({"id": id, "artist_mbid": "a1", "artist_name": "Mara Lind", "release_mbid": title.map(|_| "r1"), "release_title": title, "type": title.map(|_| "Album"),
        "year": title.map(|_| 2010), "image": null, "status": status, "created_at": now - 7200, "answered_at": null, "reason": null, "ask_again_at": null});
    r.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    r
}

#[test]
fn own_requests_show_what_became_of_them_and_can_be_withdrawn() {
    let mut app = App::signed_in();
    app.open("requests");
    let now = marquee_plugin::now() / 1000;
    let declined = json!({"answered_at": now - 5 * 86400, "reason": "Not now", "ask_again_at": now + 25 * 86400 - 60});
    let list = json!({"admin": false, "waiting": null, "lidarr": true, "open_max": 20,
        "requests": [request(1, Some("Slow Weather"), "pending", json!({})), request(2, None, "declined", declined)]});
    app.answer("/requests", 200, list);
    assert!(app.shows("requests", "Mara Lind · Album · 2010 · asked 2 hours ago"));
    assert!(app.shows("requests", "Everything by Mara Lind") && app.shows("requests", "5 days ago: Not now · you can ask again in 25 days"));
    assert!(app.out.is_empty(), "only an admin's list is asked for by an admin");
    assert_eq!(app.timer, Some(60));
    app.press("requests", "withdraw:1");
    assert!(!app.shows("requests", "withdraw:1"), "once is enough");
    let asked = app.answer_with("/requests/1", 204, &[], "");
    assert_eq!(asked.method, HttpMethod::Delete);
    app.answer("/requests", 200, json!({"admin": false, "lidarr": true, "requests": []}));
    assert!(app.shows("requests", "No requests"));
    assert_eq!((app.said, app.timer), (vec!["Request withdrawn".to_string()], None));
}

/// An admin's Requests page, with one waiting.
fn admin() -> App {
    let mut app = App::signed_in();
    app.open("requests");
    app.answer("/requests", 200, json!({"admin": true, "waiting": 1, "lidarr": true, "requests": []}));
    let by = json!({"by": [{"name": "sam", "at": 1}, {"name": "ada", "at": 2}], "error": "Lidarr did not answer"});
    app.answer("/admin/requests", 200, json!({"waiting": [request(7, Some("Slow Weather"), "pending", by)], "answered": [], "lidarr": true}));
    app
}

#[test]
fn an_admin_approves_or_hears_why_not() {
    let mut app = admin();
    assert!(app.shows("requests", "sam, ada · 2 hours ago · Lidarr did not answer"));
    app.press("requests", "approve:7");
    assert!(app.shows("requests", "Sending") && !app.shows("requests", "approve:7"));
    let asked = app.answer("/admin/requests/7/approve", 502, json!({"error": "Lidarr wants another key"}));
    assert_eq!((asked.method, asked.body.as_deref()), (HttpMethod::Post, Some("{}")));
    assert!(app.shows("requests", "approve:7"));
    app.press("requests", "approve:7");
    app.answer("/admin/requests/7/approve", 200, json!({"status": "approved", "people": 2}));
    assert_eq!(app.said, ["Lidarr wants another key", "Approved and sent to Lidarr"]);
}

#[test]
fn a_decline_takes_a_reason_and_a_poll_leaves_it_be() {
    let mut app = admin();
    app.press("requests", "decline:7");
    assert!(app.shows("requests", "Why not Slow Weather?"));
    let before = app.pages["requests"].clone();
    app.send(Event::Timer { id: "look".into() });
    app.answer("/requests", 200, json!({"admin": true, "lidarr": true, "requests": [request(9, None, "pending", json!({}))]}));
    assert_eq!(app.pages["requests"], before, "what is being typed is not drawn over");
    app.enter("requests", "reason", "Already here");
    let asked = app.answer("/admin/requests/7/decline", 200, json!({"status": "declined", "people": 2}));
    assert_eq!(asked.body.as_deref(), Some(r#"{"reason":"Already here"}"#));
    assert!(app.shows("requests", "Everything by Mara Lind"));
}

#[test]
fn an_outage_is_tried_again_a_few_times_with_the_last_list_kept() {
    let mut app = admin();
    let mut waits = vec![];
    for _ in 0..6 {
        app.send(Event::Timer { id: "look".into() });
        app.answer("/admin/requests", 200, json!({"waiting": [], "answered": []}));
        app.away("/requests");
        waits.push(app.timer);
    }
    assert_eq!(waits[..5], [2, 4, 8, 15, 30].map(Some));
    assert!(app.shows("requests", "is not answering") && app.shows("requests", "To answer"));
}

#[test]
fn an_ended_session_goes_back_to_the_sign_in() {
    let mut app = App::signed_in();
    app.open("requests");
    app.answer("/requests", 401, json!({"error": "not signed in"}));
    assert_eq!(storage::get("session"), None);
    assert!(app.shows("requests", "Not signed in"));
    app.open("account");
    app.answer("/setup/status", 200, status());
    assert!(app.shows("account", "Your sign-in has ended") && app.shows("account", "Password for sam"));
}

#[test]
fn an_older_eva_core_is_said_to_be_too_old() {
    let mut app = App::signed_in();
    app.open("requests");
    app.answer("/requests", 404, json!({"error": "not found"}));
    assert!(app.shows("requests", "too old") && app.timer.is_none());
}

#[test]
fn downloads_say_how_far_they_are_and_what_waits_for_someone() {
    let mut app = App::signed_in();
    app.open("downloads");
    let list = json!({"available": true, "recent": [],
        "active": [
            {"album_id": 1, "artist": "Aardvark Quartet", "album": "Harbour Songs", "state": "downloading", "progress": 0.424, "size_bytes": 412000000, "eta": "2999-01-01T00:00:00Z", "client": "SABnzbd", "may_act": true},
            {"album_id": 2, "artist": "Low Tide Choir", "album": "Ebb", "state": "import", "progress": 1.0, "import_note": "2 of 9 tracks do not match", "may_act": true}],
        "waiting": [{"album_id": 3, "artist": "Mara Lind", "album": "Glass Rooms", "state": "waiting", "may_act": true}],
        "not_found": [{"album_id": 4, "artist": "Mara Lind", "album": "Snow Line", "state": "waiting", "searched_at": "2020-01-01T00:00:00Z", "may_act": true},
            {"album_id": 5, "artist": "Mara Lind", "album": "Slow Weather", "state": "waiting", "searched_at": null, "may_act": false}]});
    app.answer("/downloads", 200, list.clone());
    assert!(app.shows("downloads", "Aardvark Quartet · 42% · 412 MB · ") && app.shows("downloads", " min left · SABnzbd"));
    assert!(app.shows("downloads", "Held back") && app.shows("downloads", "2 of 9 tracks do not match · import it in"));
    assert!(!app.shows("downloads", "search:3") && !app.shows("downloads", "search:5"), "only what was not found, and is one's own");
    assert_eq!(app.timer, Some(5));
    app.press("downloads", "search:4");
    app.answer_with("/downloads/4/search", 202, &[], "");
    app.answer("/downloads", 200, list);
    assert_eq!(app.said, ["Lidarr is searching again"]);
}

#[test]
fn a_download_held_back_is_followed_until_eva_core_has_looked_at_it() {
    let mut app = App::signed_in();
    app.open("downloads");
    let held = |note: Value| json!({"available": true, "waiting": [], "not_found": [],
        "active": [{"album_id": 2, "artist": "Low Tide Choir", "album": "Ebb", "state": "import", "progress": 1.0, "message": "Has missing tracks", "import_note": note, "may_act": true}]});
    app.answer("/downloads", 200, held(Value::Null));
    assert!(app.shows("downloads", "Has missing tracks · eva-core may import it by itself") && app.timer == Some(30));
    app.send(Event::Timer { id: "look".into() });
    app.answer("/downloads", 200, held(json!("Import sent to Lidarr. 9 files")));
    assert!(app.shows("downloads", "On its way") && app.shows("downloads", "\"Importing\"") && !app.shows("downloads", "web page"));
    assert_eq!(app.timer, Some(5));
    app.send(Event::Timer { id: "look".into() });
    app.answer("/downloads", 200, held(json!("2 of 9 tracks do not match")));
    assert!(app.shows("downloads", "2 of 9 tracks do not match · import it in") && app.timer.is_none());
}

#[test]
fn downloads_are_read_again_only_while_there_is_something_to_see() {
    let mut app = App::signed_in();
    app.open("downloads");
    let one = |state: &str| json!({"available": true, "active": [{"album": "Ebb", "artist": "Low Tide Choir", "state": state}], "waiting": [], "not_found": []});
    app.answer("/downloads", 200, one("queued"));
    app.eva.used -= WATCHED;
    app.send(Event::Timer { id: "look".into() });
    app.answer("/downloads", 200, one("importing"));
    assert_eq!(app.timer, Some(60), "slower once the page was left alone");
    app.send(Event::Timer { id: "look".into() });
    app.answer("/downloads", 200, one("warning"));
    assert_eq!(app.timer, None);
    app.open("downloads");
    app.answer("/downloads", 200, json!({"available": false, "active": [], "waiting": [], "not_found": []}));
    assert!(app.shows("downloads", "no Lidarr") && app.timer.is_none());
}

/// The section of Search with an artist open in it.
fn artist(admin: bool, requests: Value) -> App {
    let mut app = App::signed_in();
    app.search("mara & co");
    let hit = json!({"mbid": "a1", "name": "Mara Lind", "type": "Person", "area": "Sweden", "disambiguation": "", "image_url": "https://cdn-images.dzcdn.net/images/artist/x/1000x1000-000000-80-0-0.jpg", "navidrome_id": null});
    let far = json!({"mbid": "a2", "name": "Low Tide Choir", "image_url": "https://img.example.com/2.jpg", "navidrome_id": "n2"});
    app.answer("/catalog/search?q=mara%20%26%20co", 200, json!({"artists": [hit, far]}));
    app.press("$search", "artist:a1");
    app.answer("/requests", 200, json!({"admin": admin, "lidarr": true, "requests": requests}));
    app
}

fn release(id: &str, title: &str, kind: &str, state: Value) -> Value {
    json!({"mbid": id, "title": title, "type": kind, "secondary_types": [], "first_release_date": "2010-09-01", "state": state, "dl": 0.5})
}

fn releases(list: Value) -> Value {
    json!({"mbid": "a1", "name": "Mara Lind", "type": "Person", "area": "Sweden", "begin": "1984-02", "disambiguation": "", "releases": list, "fetch": {"available": true}, "notice": null})
}

#[test]
fn a_search_adds_artists_in_the_library_or_not() {
    let mut app = App::signed_in();
    app.search("x");
    let hit = |mbid: &str, url: &str, owned: Value| json!({"mbid": mbid, "name": "Mara Lind", "area": "Sweden", "type": "Person", "image_url": url, "navidrome_id": owned});
    let ours = hit("a3", "", json!("n3"));
    app.answer("/catalog/search?q=x", 200, json!({"artists": [hit("a1", "https://cdn-images.dzcdn.net/images/artist/x/1000x1000-000000-80-0-0.jpg", Value::Null), hit("a2", "https://img.example.com/2.jpg", Value::Null), ours]}));
    assert!(app.shows("$search", "Artists on eva-core") && app.shows("$search", "Person · Sweden") && app.shows("$search", "artist:a3") && app.shows("$search", "In your library"));
    assert!(app.shows("$search", "/x/500x500-000000") && !app.shows("$search", "img.example.com"), "pictures only from the host that was allowed");
    app.search("y");
    app.answer("/catalog/search?q=y", 200, json!({"artists": []}));
    assert!(app.pages["$search"].is_empty());
    app.search("");
    assert!(app.out.is_empty() && app.pages["$search"].is_empty());
}

#[test]
fn a_busy_musicbrainz_is_asked_again_in_a_while_and_not_forever() {
    let mut app = App::signed_in();
    app.search("mara");
    let busy = json!({"error": "upstream: HTTP status server error (503 Service Unavailable)"});
    for wait in [Some(5), Some(15), Some(30), Some(60), None] {
        app.answer("/catalog/search?q=mara", 502, busy.clone());
        assert!(app.shows("$search", "is busy") && app.shows("$search", "retry") && !app.shows("$search", "503"));
        assert_eq!(app.timer, wait);
        app.send(Event::Timer { id: "look".into() });
        if wait.is_none() {
            app.out.clear();
        }
    }
    // A reason of eva-core's own is shown as it is, and not tried again.
    app.search("lind");
    app.answer("/catalog/search?q=lind", 502, json!({"error": "Lidarr wants another key"}));
    assert!(app.shows("$search", "Lidarr wants another key") && app.timer.is_none());
}

#[test]
fn an_answer_to_an_earlier_search_is_left_unread() {
    let mut app = App::signed_in();
    app.search("mar");
    app.search("mara");
    app.answer("/catalog/search?q=mar", 200, json!({"artists": [{"mbid": "a9", "name": "Marrow"}]}));
    assert!(app.pages["$search"].is_empty());
    app.away("/catalog/search?q=mara");
    assert!(app.shows("$search", "is not answering") && app.timer == Some(2));
    app.send(Event::Timer { id: "look".into() });
    app.answer("/catalog/search?q=mara", 404, json!({"error": "not found"}));
    assert!(app.pages["$search"].is_empty(), "an older eva-core has nothing to add");
}

#[test]
fn a_search_goes_nowhere_without_a_session() {
    let mut app = App::new();
    app.server(Some(SERVER));
    app.search("mara");
    assert!(app.out.is_empty() && app.pages["$search"].is_empty());
}

#[test]
fn an_admin_gets_a_release_and_sees_it_come() {
    let mut app = artist(true, json!([]));
    app.answer("/catalog/artists/a1", 200, releases(json!([release("r1", "Slow Weather", "Album", Value::Null), release("r2", "Glass Rooms", "EP", json!("library"))])));
    assert!(app.shows("$search", "Person · Sweden · 1984") && app.shows("$search", "In your library") && !app.shows("$search", "get:r2"));
    app.press("$search", "get:r1");
    let asked = app.answer("/catalog/artists/a1/fetch", 202, json!({"status": "sent"}));
    assert_eq!(serde_json::from_str::<Value>(asked.body.as_deref().unwrap()).unwrap(), json!({"name": "Mara Lind", "release_group_mbid": "r1"}));
    assert!(app.shows("$search", "\"Sent\"") && !app.shows("$search", "get:r1"));
    assert_eq!((app.said.clone(), app.timer), (vec!["Sent to Lidarr".to_string()], Some(10)));
    app.send(Event::Timer { id: "look".into() });
    app.answer("/catalog/artists/a1", 200, releases(json!([release("r1", "Slow Weather", "Album", json!("downloading"))])));
    assert!(app.shows("$search", "2010 · 50%"));
    app.answer("/requests", 200, json!({"admin": true, "lidarr": true, "requests": []}));
    app.send(Event::Timer { id: "look".into() });
    app.answer("/catalog/artists/a1", 200, releases(json!([release("r1", "Slow Weather", "Album", json!("library"))])));
    assert!(app.out.is_empty(), "only the artist is read again: {:?}", app.out);
    assert_eq!(app.timer, None);
    app.press("$search", "back");
    assert!(app.shows("$search", "artist:a1"));
}

#[test]
fn releases_stay_when_musicbrainz_is_too_busy_to_list_them_again() {
    let mut app = artist(true, json!([]));
    let mut cut = releases(json!([]));
    cut["notice"] = json!("MusicBrainz is busy");
    app.answer("/catalog/artists/a1", 200, cut.clone());
    assert!(app.shows("$search", "MusicBrainz is busy") && app.timer == Some(5), "asked again by itself");
    app.send(Event::Timer { id: "look".into() });
    app.answer("/catalog/artists/a1", 200, releases(json!([release("r1", "Slow Weather", "Album", Value::Null)])));
    assert!(!app.shows("$search", "MusicBrainz is busy") && app.timer.is_none());
    app.press("$search", "get:r1");
    app.answer("/catalog/artists/a1/fetch", 202, json!({"status": "sent"}));
    app.send(Event::Timer { id: "look".into() });
    app.answer("/catalog/artists/a1", 200, cut);
    assert!(app.shows("$search", "Slow Weather") && app.shows("$search", "\"Sent\"") && app.shows("$search", "MusicBrainz is busy"));
    assert_eq!(app.timer, Some(5));
    app.send(Event::Timer { id: "look".into() });
    app.away("/catalog/artists/a1");
    assert!(app.shows("$search", "Slow Weather") && app.shows("$search", "is not answering"));
}

#[test]
fn a_release_only_searched_for_is_looked_at_once_a_minute() {
    let mut app = artist(true, json!([]));
    app.answer("/catalog/artists/a1", 200, releases(json!([release("r1", "Slow Weather", "Album", json!("searching"))])));
    assert_eq!(app.timer, Some(60));
    app.send(Event::Timer { id: "look".into() });
    app.answer("/catalog/artists/a1", 200, releases(json!([release("r1", "Slow Weather", "Album", json!("queued"))])));
    assert_eq!(app.timer, Some(10));
}

#[test]
fn anyone_else_requests_and_can_take_it_back() {
    let own = json!([request(4, Some("Slow Weather"), "pending", json!({}))]);
    let mut app = artist(false, own);
    app.answer("/catalog/artists/a1", 200, releases(json!([release("r1", "Slow Weather", "Album", Value::Null), release("r2", "Glass Rooms", "Album", json!("unmonitored"))])));
    assert!(app.shows("$search", "withdraw:4") && app.shows("$search", "\"Request\""));
    app.press("$search", "get:r2");
    app.answer("/catalog/artists/a1/fetch", 400, json!({"error": "bad request: turned down lately, try in 12 days"}));
    assert_eq!(app.said, ["turned down lately, try in 12 days"]);
    app.press("$search", "withdraw:4");
    app.answer("/requests/4", 204, json!(null));
}

#[test]
fn everything_is_asked_for_only_after_a_second_press() {
    let mut app = artist(true, json!([]));
    let many = (0..60).map(|i| release(&format!("r{i}"), "One", "Single", Value::Null)).collect::<Vec<_>>();
    app.answer("/catalog/artists/a1", 200, releases(json!(many)));
    assert_eq!(app.json("$search").matches("get:r").count(), artist::SHOWN);
    app.press("$search", "show-all");
    assert_eq!(app.json("$search").matches("get:r").count(), 60);
    app.press("$search", "all");
    assert!(app.out.is_empty() && app.shows("$search", "all 60 releases"));
    app.press("$search", "all-yes");
    let asked = app.answer("/catalog/artists/a1/fetch", 202, json!({"status": "sent"}));
    assert!(asked.body.unwrap().contains("\"whole_discography\":true"));
    assert!(app.shows("$search", "Everything was sent to Lidarr") && !app.shows("$search", "get:r"));
}

fn picks(state: &str, items: Value) -> Value {
    json!({"status": {"state": state, "generated_at": "2026-01-01T00:00:00Z", "error": "ListenBrainz did not answer", "phase": "artists like yours, 12 of 40"},
        "sections": [{"id": "for_you", "title": "Picked for you", "items": items}], "mode": "balanced"})
}

#[test]
fn picks_open_their_artist_and_say_why() {
    let mut app = App::signed_in();
    app.open("discover");
    let pick = json!({"mbid": "a1", "name": "Mara Lind", "image_url": null, "because_of": ["Low Tide Choir", "Mira Vance"], "note": null, "tags": ["ambient"]});
    let tagged = json!({"mbid": "a2", "name": "Atlas & Fern", "because_of": [], "note": null, "tags": ["folk", "indie"]});
    let owned = json!({"mbid": null, "navidrome_id": "n1", "name": "Low Tide Choir", "because_of": null, "note": "31 plays", "tags": []});
    app.answer("/discover", 200, picks("ready", json!([pick, tagged, owned])));
    assert!(app.shows("discover", "Because of Low Tide Choir") && app.shows("discover", "folk, indie") && !app.shows("discover", "31 plays"));
    assert_eq!(app.timer, None);
    app.press("discover", "artist:a1");
    assert!(app.shows("discover", "Loading Mara Lind"));
    app.answer("/catalog/artists/a1", 200, releases(json!([])));
    app.press("discover", "back");
    assert!(app.shows("discover", "Picked for you"));
}

#[test]
fn new_picks_are_waited_for_with_the_last_ones_kept() {
    let mut app = App::signed_in();
    app.open("discover");
    let pick = json!([{"mbid": "a1", "name": "Mara Lind", "tags": []}]);
    app.answer("/discover", 200, picks("ready", pick.clone()));
    app.press("discover", "refresh");
    app.answer("/discover/refresh", 409, json!(""));
    app.answer("/discover", 200, picks("running", pick.clone()));
    assert!(app.shows("discover", "Finding new picks · artists like yours, 12 of 40") && app.shows("discover", "Mara Lind"));
    assert_eq!((app.timer, app.said.len()), (Some(3), 0));
    app.send(Event::Timer { id: "look".into() });
    app.answer("/discover", 200, picks("failed", pick));
    assert!(app.shows("discover", "ListenBrainz did not answer") && app.timer.is_none());
}

#[test]
fn a_first_build_is_busy_until_there_are_picks() {
    let mut app = App::signed_in();
    app.open("discover");
    app.answer("/discover", 200, picks("running", json!([])));
    assert!(app.shows("discover", "\"busy\":true") && app.timer == Some(3));
    app.send(Event::Timer { id: "look".into() });
    app.answer("/discover", 200, picks("ready", json!([])));
    assert!(app.shows("discover", "No picks yet") && app.shows("discover", "refresh"));
}

#[test]
fn every_page_of_the_manifest_is_shown_from_the_start() {
    let manifest = include_str!("../plugin.toml");
    let app = App::new();
    assert!(!app.pages.contains_key("$search"), "nothing is searched for");
    for page in Page::ALL.into_iter().filter(|&p| p != Page::Search) {
        assert!(manifest.contains(&format!("id = \"{}\"", page.id())) && app.pages.contains_key(page.id()), "{page:?}");
    }
    assert_eq!(manifest.matches("[[pages]]").count(), Page::ALL.len() - 1);
}
