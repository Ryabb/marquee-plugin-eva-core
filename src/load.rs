//! What a page has from eva-core, and how it stands while there is nothing or something is wrong.

use marquee_plugin::ui::{Node, Tone};
use serde::de::DeserializeOwned;

use crate::api::{self, Answer};
use crate::nodes::{busy, notice, row_button, toned};
use crate::words::{Words, fill};

/// Seconds before each further try while eva-core does not answer: an update takes a few.
const RETRY: [u64; 5] = [2, 4, 8, 15, 30];
/// The same while a service it asks is busy: it has tried three times itself by then, and asking
/// sooner keeps the service busy.
pub const BUSY_RETRY: [u64; 4] = [5, 15, 30, 60];

#[derive(Debug, Default, PartialEq)]
enum Trouble {
    #[default]
    None,
    Away,
    Busy,
    /// 404 on the whole route: an eva-core from before it.
    Old,
    Said(String),
}

/// A list or page read from one route: the last one read stays while it is read again.
#[derive(Debug)]
pub struct Load<T> {
    pub data: Option<T>,
    trouble: Trouble,
    /// Answers that did not come in a row.
    missed: usize,
}

impl<T> Default for Load<T> {
    fn default() -> Self {
        Load { data: None, trouble: Trouble::None, missed: 0 }
    }
}

impl<T: DeserializeOwned> Load<T> {
    pub fn answered(&mut self, answer: Answer, w: &Words) {
        self.missed = if matches!(answer, Answer::Away | Answer::Busy) { self.missed + 1 } else { 0 };
        self.trouble = match answer {
            Answer::Good { body, .. } => match api::parse(&body) {
                Some(data) => {
                    self.data = Some(data);
                    Trouble::None
                }
                None => Trouble::Said(w.odd_answer.into()),
            },
            Answer::Away => Trouble::Away,
            Answer::Busy => Trouble::Busy,
            Answer::Missing => Trouble::Old,
            Answer::Wait(seconds) => Trouble::Said(fill(w.too_many, seconds)),
            Answer::No(why) => Trouble::Said(why),
            Answer::Conflict => Trouble::Said(w.needs_setup.into()),
            // Handled before it gets here: the session is over.
            Answer::SignIn => Trouble::None,
        };
    }

    /// Not answered yet, or by an eva-core that cannot: for a place that then shows nothing.
    pub fn nothing_to_say(&self) -> bool {
        self.trouble == Trouble::Old || (self.trouble == Trouble::None && self.data.is_none())
    }

    /// Seconds until it is worth asking again after no answer; `None` when it did answer, or
    /// has not for long enough to leave it to the user.
    pub fn retry(&self) -> Option<u64> {
        let waits = if self.trouble == Trouble::Busy { &BUSY_RETRY[..] } else { &RETRY[..] };
        waits.get(self.missed.checked_sub(1)?).copied()
    }

    /// The page: what `show` makes of the data, with what is wrong over it; or, with none yet,
    /// what is wrong alone.
    pub fn page(&self, w: &Words, loading: &str, show: impl FnOnce(&T) -> Vec<Node>) -> Vec<Node> {
        let retry = || Some(row_button("retry", w.retry));
        match (&self.trouble, &self.data) {
            (Trouble::Old, _) => vec![notice(w.old, w.old_text, Tone::Plain, None)],
            (Trouble::None, Some(data)) => show(data),
            (Trouble::None, None) => vec![busy(loading)],
            (Trouble::Away, None) => vec![notice(w.away, w.away_text, Tone::Attention, retry())],
            (Trouble::Busy, None) => vec![notice(w.busy, w.busy_text, Tone::Attention, retry())],
            (Trouble::Said(why), None) => vec![notice(w.failed, why, Tone::Attention, retry())],
            (Trouble::Away, Some(data)) => over(format!("{}. {}", w.away, w.away_text), show(data)),
            (Trouble::Busy, Some(data)) => over(format!("{}. {}", w.busy, w.busy_text), show(data)),
            (Trouble::Said(why), Some(data)) => over(why.clone(), show(data)),
        }
    }
}

fn over(why: String, mut page: Vec<Node>) -> Vec<Node> {
    page.insert(0, toned(why, Tone::Attention));
    page
}
