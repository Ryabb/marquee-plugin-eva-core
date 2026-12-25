//! The Find page: artists by name, beyond the library, to open and ask for.

use marquee_plugin::HttpMethod;
use marquee_plugin::ui::{Node, Tone};
use serde::Deserialize;

use crate::api::Answer;
use crate::load::Load;
use crate::nodes::{artist_tile, field, node, notice};
use crate::words::fill;
use crate::{Eva, Job, Page};

/// The longest name eva-core looks for, in characters.
const LONGEST: usize = 100;

/// `GET /catalog/search`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Found {
    pub artists: Vec<Hit>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Hit {
    pub mbid: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub area: Option<String>,
    pub disambiguation: Option<String>,
    pub image_url: Option<String>,
    /// The library has the artist.
    pub navidrome_id: Option<String>,
}

#[derive(Debug, Default)]
pub struct Find {
    query: String,
    pub load: Load<Found>,
}

impl Eva {
    pub fn find_page(&self) -> Vec<Node> {
        let w = self.words();
        if let Some(view) = self.views.get(&Page::Find) {
            return self.artist_page(view, w.back_to_search);
        }
        let f = &self.find;
        let mut page = vec![field("query", w.find, &f.query, w.find_hint, false)];
        if f.query.is_empty() {
            return page;
        }
        page.extend(f.load.page(w, &fill(w.finding, &f.query), |found| {
            if found.artists.is_empty() {
                return vec![notice(&fill(w.none_found, &f.query), "", Tone::Plain, None)];
            }
            let line = |h: &Hit| match (&h.navidrome_id, &h.disambiguation) {
                (Some(_), _) => w.in_library.to_string(),
                (None, Some(about)) if !about.is_empty() => about.clone(),
                _ => [&h.kind, &h.area].into_iter().flatten().cloned().collect::<Vec<_>>().join(" · "),
            };
            vec![node(marquee_plugin::ui::Body::Tiles { tiles: found.artists.iter().map(|h| artist_tile(&h.mbid, &h.name, line(h), h.image_url.as_deref())).collect() })]
        }));
        page
    }

    pub fn find_opened(&mut self) {
        if self.views.contains_key(&Page::Find) {
            self.artist_opened(Page::Find);
        } else if !self.find.query.is_empty() && self.find.load.data.is_none() {
            let q = self.find.query.clone();
            self.ask(Job::Find(q.clone()), HttpMethod::Get, &format!("/catalog/search?q={}", encoded(&q)), None);
        }
    }

    pub fn find_pressed(&mut self, id: &str) {
        if self.views.contains_key(&Page::Find) {
            self.artist_pressed(Page::Find, id);
        } else if id == "retry" {
            self.find_opened();
        } else if let Some(mbid) = id.strip_prefix("artist:") {
            let name = self.find.load.data.iter().flat_map(|f| &f.artists).find(|h| h.mbid == mbid).map(|h| h.name.clone());
            self.open_artist(Page::Find, mbid, &name.unwrap_or_default());
        }
    }

    pub fn find_submitted(&mut self, id: &str, value: &str) {
        if id == "query" {
            self.find = Find { query: value.chars().take(LONGEST).collect(), load: Load::default() };
            self.find_opened();
        }
    }

    pub fn find_answered(&mut self, query: &str, answer: Answer) {
        let w = self.words();
        if self.find.query == query {
            self.find.load.answered(answer, w);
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
