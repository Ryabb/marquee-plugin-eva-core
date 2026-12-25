//! Short ways to make a page's nodes, beside the SDK's own.

use marquee_plugin::ui::{Body, Node, RowButton, Tone};
// The SDK does not pass this one on yet.
use plugin_api::ui::Tile;

pub fn node(body: Body) -> Node {
    Node { id: None, body }
}

pub fn toned(text: impl Into<String>, tone: Tone) -> Node {
    node(Body::Text { text: text.into(), tone })
}

pub fn section(title: impl Into<String>, note: impl Into<String>, children: Vec<Node>) -> Node {
    node(Body::Section { title: title.into(), note: note.into(), children })
}

pub fn row_button(id: impl Into<String>, label: &str) -> RowButton {
    RowButton { id: id.into(), label: label.into() }
}

pub fn field(id: &str, label: impl Into<String>, value: &str, placeholder: &str, secret: bool) -> Node {
    Node { id: Some(id.into()), body: Body::Field { label: label.into(), value: value.into(), placeholder: placeholder.into(), secret } }
}

pub fn busy(title: &str) -> Node {
    node(Body::Notice { title: title.into(), text: String::new(), tone: Tone::Plain, busy: true, button: None })
}

/// Where a page stands when it has nothing else to show.
pub fn notice(title: &str, text: impl Into<String>, tone: Tone, button: Option<RowButton>) -> Node {
    node(Body::Notice { title: title.into(), text: text.into(), tone, busy: false, button })
}

/// Where Deezer keeps the artist pictures eva-core points to, and the plugin may fetch from
/// (plugin.toml). eva-core passes them on itself only with its cookie, which the app has not.
const PICTURES: &str = "https://cdn-images.dzcdn.net/";

/// An artist to open, by its MusicBrainz ID; the picture is left out when it is anywhere else.
pub fn artist_tile(mbid: &str, name: &str, line: String, image: Option<&str>) -> Tile {
    // They come 1000 px wide; a tile shows at most 400.
    let image = image.filter(|i| i.starts_with(PICTURES)).map(|i| i.replace("/1000x1000-", "/500x500-")).unwrap_or_default();
    Tile { id: Some(format!("artist:{mbid}")), title: name.into(), line, image, round: true }
}
