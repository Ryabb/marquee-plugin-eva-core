//! The plugin's section of the app's Search: artists in the library or not, to open and ask for
//! what is missing of theirs.

use marquee_plugin::HttpMethod;
use marquee_plugin::ui::{Body, Node};
use serde::Deserialize;

use crate::api::Answer;
use crate::load::Load;
use crate::nodes::{artist_tile, node, section};
use crate::words::Words;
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
    /// The library has the artist, though maybe not all of their releases.
    navidrome_id: Option<String>,
}

impl Hit {
    fn about(&self, w: &Words) -> String {
        match &self.disambiguation {
            _ if self.navidrome_id.is_some() => w.in_library.into(),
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
    /// Nothing at all while eva-core knows of no such artist.
    pub fn search_section(&self) -> Vec<Node> {
        let w = self.words();
        if let Some(view) = self.views.get(&Page::Search) {
            return self.artist_page(view, w.back_to_search);
        }
        if self.session.is_none() || self.search.query.is_empty() || self.search.load.nothing_to_say() || self.search.load.data.as_ref().is_some_and(|f| f.artists.is_empty()) {
            return vec![];
        }
        let tiles = |f: &Found| f.artists.iter().map(|h| artist_tile(&h.mbid, &h.name, h.about(w), h.image_url.as_deref())).collect();
        vec![section(w.artists, w.artists_note, self.search.load.page(w, "", |f| vec![node(Body::Tiles { tiles: tiles(f) })]))]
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
