//! The plugin's section of the app's Search: artists beyond the library, to open and ask for.

use marquee_plugin::HttpMethod;
use marquee_plugin::ui::{Body, Node};
use serde::Deserialize;

use crate::api::Answer;
use crate::load::Load;
use crate::nodes::{artist_tile, node, section};
use crate::{Eva, Job, Page};

/// `GET /catalog/search`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Found {
    artists: Vec<Hit>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Hit {
    mbid: String,
    name: String,
    #[serde(rename = "type")]
    kind: Option<String>,
    area: Option<String>,
    disambiguation: Option<String>,
    image_url: Option<String>,
    /// The library has the artist, and so the app's own results do.
    navidrome_id: Option<String>,
}

impl Hit {
    fn about(&self) -> String {
        match &self.disambiguation {
            Some(about) if !about.is_empty() => about.clone(),
            _ => [&self.kind, &self.area].into_iter().flatten().cloned().collect::<Vec<_>>().join(" · "),
        }
    }
}

#[derive(Debug, Default)]
pub struct Search {
    /// What the app last said is searched for.
    pub query: String,
    pub load: Load<Found>,
}

impl Eva {
    /// Nothing at all while there is nothing to add to the library's own results.
    pub fn search_section(&self) -> Vec<Node> {
        let w = self.words();
        if let Some(view) = self.views.get(&Page::Search) {
            return self.artist_page(view, w.back_to_search);
        }
        let beyond = |f: &Found| f.artists.iter().filter(|h| h.navidrome_id.is_none()).map(|h| artist_tile(&h.mbid, &h.name, h.about(), h.image_url.as_deref())).collect::<Vec<_>>();
        if self.session.is_none() || self.search.query.is_empty() || self.search.load.nothing_to_say() || self.search.load.data.as_ref().is_some_and(|f| beyond(f).is_empty()) {
            return vec![];
        }
        vec![section(w.beyond, "", self.search.load.page(w, "", |f| vec![node(Body::Tiles { tiles: beyond(f) })]))]
    }

    /// Something else is searched for, or nothing any more.
    pub fn searched(&mut self, query: String) {
        self.views.remove(&Page::Search);
        self.search = Search { query, load: Load::default() };
        self.search_opened();
    }

    pub fn search_opened(&mut self) {
        let q = &self.search.query;
        if self.session.is_none() {
            return;
        }
        if self.views.contains_key(&Page::Search) {
            self.artist_opened(Page::Search);
        } else if !q.is_empty() && self.search.load.data.is_none() {
            let path = format!("/catalog/search?q={}", encoded(q));
            self.ask(Job::Search(q.clone()), HttpMethod::Get, &path, None);
        }
    }

    pub fn search_pressed(&mut self, id: &str) {
        if self.views.contains_key(&Page::Search) {
            self.artist_pressed(Page::Search, id);
        } else if id == "retry" {
            self.search_opened();
        } else if let Some(mbid) = id.strip_prefix("artist:") {
            let name = self.search.load.data.iter().flat_map(|f| &f.artists).find(|h| h.mbid == mbid).map(|h| h.name.clone());
            self.open_artist(Page::Search, mbid, &name.unwrap_or_default());
        }
    }

    pub fn search_answered(&mut self, query: &str, answer: Answer) {
        let w = self.words();
        if self.search.query == query {
            self.search.load.answered(answer, w);
        }
    }
}

/// As the value of a URL's query.
fn encoded(s: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.~".contains(&b);
    s.bytes().map(|b| if plain(b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_name_goes_into_an_address_as_utf_8() {
        assert_eq!(super::encoded("Atlas & Fern"), "Atlas%20%26%20Fern");
        assert_eq!(super::encoded("Sigur Rós?"), "Sigur%20R%C3%B3s%3F");
    }
}
