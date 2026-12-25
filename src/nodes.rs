//! Short ways to make a page's nodes, beside the SDK's own.

use marquee_plugin::ui::{Body, Node, RowButton, Tone};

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
