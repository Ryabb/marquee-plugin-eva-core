//! What goes to eva-core and how its answers read. Every route is under `/api/v1` of the server
//! Marquee Player is signed in to, and all but two want the session cookie a sign-in gives.

use std::collections::BTreeMap;

use marquee_plugin::{HttpMethod, HttpRequest, HttpResult, storage};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

const COOKIE: &str = "eva_session";
const SESSION: &str = "session";
/// Seconds: eva-core may ask Navidrome, Lidarr and MusicBrainz before it answers.
const TIMEOUT: u32 = 90;

/// A sign-in, as kept in the plugin's storage: the cookie, never the password.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    /// The address it was made at: the cookie is sent nowhere else.
    pub server: String,
    pub cookie: String,
    pub user: String,
}

impl Session {
    pub fn load() -> Option<Session> {
        serde_json::from_str(&storage::get(SESSION)?).ok()
    }

    pub fn save(&self) -> bool {
        serde_json::to_string(self).is_ok_and(|s| storage::set(SESSION, &s).is_ok())
    }

    pub fn forget() {
        storage::remove(SESSION);
    }
}

/// A request to `path` (after `/api/v1`), with the session's cookie when there is one and
/// `body` as JSON.
pub fn request(id: String, method: HttpMethod, server: &str, path: &str, session: Option<&Session>, body: Option<serde_json::Value>) -> HttpRequest {
    let mut headers = BTreeMap::from([("Accept".to_string(), "application/json".to_string())]);
    if let Some(s) = session.filter(|s| s.server == server) {
        headers.insert("Cookie".into(), format!("{COOKIE}={}", s.cookie));
    }
    if body.is_some() {
        headers.insert("Content-Type".into(), "application/json".into());
    }
    HttpRequest { id, method, url: format!("{server}/api/v1{path}"), headers, body: body.map(|b| b.to_string()), timeout: Some(TIMEOUT) }
}

/// An answer, by what the plugin does about it.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Good { body: String, cookie: Option<String> },
    /// 401: not signed in, or not any more; from a sign-in, a wrong name or password.
    SignIn,
    /// 404: this eva-core has no such route, or no such thing.
    Missing,
    /// 409.
    Conflict,
    /// 429: ask again after this many seconds.
    Wait(u64),
    /// Nothing there, or a proxy with nothing behind it: down, or restarting after an update.
    Away,
    /// 502 with only a failed request of eva-core's own as the reason: a service it asks, often
    /// MusicBrainz, was busy or did not answer. Worth asking again soon.
    Busy,
    /// Anything else, with eva-core's reason, which is written to be shown.
    No(String),
}

pub fn read(result: HttpResult) -> Answer {
    let (status, headers, body) = match result {
        HttpResult::Ok { status, headers, body } => (status, headers, body),
        HttpResult::Failed { .. } => return Answer::Away,
        HttpResult::Refused { why } => return Answer::No(why),
    };
    #[derive(Deserialize)]
    struct Reason {
        error: String,
    }
    let reason = || serde_json::from_str::<Reason>(&body).ok().map(|r| r.error.strip_prefix("bad request: ").unwrap_or(&r.error).to_string());
    match status {
        200..=299 => Answer::Good { cookie: headers.get("set-cookie").and_then(|c| session_cookie(c)), body },
        401 => Answer::SignIn,
        404 => Answer::Missing,
        409 => Answer::Conflict,
        429 => Answer::Wait(headers.get("retry-after").and_then(|s| s.trim().parse().ok()).unwrap_or(60)),
        // eva-core answers 502 itself, with a reason, when a service it asks fails.
        502..=504 => match reason() {
            None => Answer::Away,
            Some(why) if why.starts_with("upstream: ") => Answer::Busy,
            Some(why) => Answer::No(why),
        },
        _ => Answer::No(reason().unwrap_or_else(|| format!("HTTP {status}"))),
    }
}

/// The session's value among the cookies set, one to a line; the others are not kept.
fn session_cookie(set: &str) -> Option<String> {
    let value = set.lines().find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('='))?.split(';').next()?.trim();
    let plain = !value.is_empty() && value.len() <= 512 && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.~+/=".contains(&b));
    plain.then(|| value.to_string())
}

/// A body as `T`; `None` when it is not what eva-core sends (a proxy's page, say).
pub fn parse<T: DeserializeOwned>(body: &str) -> Option<T> {
    serde_json::from_str(body).ok()
}

/// `/setup/status`, which only eva-core answers.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Setup {
    pub needs_setup: bool,
    pub version: String,
}

/// `/auth/login`.
#[derive(Debug, Deserialize)]
pub struct Login {
    pub username: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(status: u16, headers: &[(&str, &str)], body: &str) -> HttpResult {
        HttpResult::Ok { status, headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), body: body.into() }
    }

    #[test]
    fn only_the_session_cookie_is_kept() {
        let set = "other=1; Path=/\neva_session=ab12; HttpOnly; SameSite=Lax; Path=/";
        assert_eq!(read(ok(200, &[("set-cookie", set)], "{}")), Answer::Good { body: "{}".into(), cookie: Some("ab12".into()) });
        for bad in ["other=1", "eva_session=; Path=/", "eva_session_old=1", "eva_session=a b"] {
            assert_eq!(session_cookie(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_reason_is_shown_and_an_outage_is_not_one() {
        assert_eq!(read(ok(400, &[], r#"{"error":"bad request: turned down"}"#)), Answer::No("turned down".into()));
        assert_eq!(read(ok(502, &[], r#"{"error":"Lidarr is down"}"#)), Answer::No("Lidarr is down".into()));
        assert_eq!(read(ok(502, &[], "<html>Bad gateway</html>")), Answer::Away);
        assert_eq!(read(HttpResult::Failed { why: "timed out".into() }), Answer::Away);
        assert_eq!(read(ok(429, &[("retry-after", "42")], "{}")), Answer::Wait(42));
        assert_eq!(read(ok(500, &[], "")), Answer::No("HTTP 500".into()));
    }

    #[test]
    fn the_cookie_goes_only_to_the_server_that_gave_it() {
        let s = Session { server: "http://music.example:4600".into(), cookie: "ab".into(), user: "sam".into() };
        let to = |server| request("r1".into(), HttpMethod::Get, server, "/requests", Some(&s), None);
        assert_eq!(to("http://music.example:4600").headers["Cookie"], "eva_session=ab");
        assert_eq!(to("http://music.example:4600").url, "http://music.example:4600/api/v1/requests");
        assert!(!to("http://other.example").headers.contains_key("Cookie"));
    }
}
