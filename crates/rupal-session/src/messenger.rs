//! `messenger` (`Drupal\Core\Messenger\Messenger`): flash messages in the
//! session flash bag (`_symfony_flashes`), by type, in order.
//!
//! PHP stores `Markup` objects and strings; Rupal stores a markup message
//! as `{"__markup": "..."}` and a plain message as a JSON string, so that a
//! template escapes plain strings and prints markup as is, like PHP.

use serde_json::{Map, Value as Json};

use crate::session::Session;

/// `MessengerInterface::TYPE_STATUS`.
pub const TYPE_STATUS: &str = "status";
/// `MessengerInterface::TYPE_WARNING`.
pub const TYPE_WARNING: &str = "warning";
/// `MessengerInterface::TYPE_ERROR`.
pub const TYPE_ERROR: &str = "error";

/// One message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// A string (escaped when printed).
    Plain(String),
    /// A `MarkupInterface` object (`Markup::create()`): printed as is.
    Markup(String),
}

impl Message {
    /// The text.
    pub fn text(&self) -> &str {
        match self {
            Self::Plain(s) | Self::Markup(s) => s,
        }
    }

    fn to_json(&self) -> Json {
        match self {
            Self::Plain(s) => Json::String(s.clone()),
            Self::Markup(s) => {
                let mut m = Map::new();
                m.insert("__markup".into(), Json::String(s.clone()));
                Json::Object(m)
            }
        }
    }

    fn from_json(j: &Json) -> Option<Self> {
        match j {
            Json::String(s) => Some(Self::Plain(s.clone())),
            Json::Object(o) => o
                .get("__markup")
                .and_then(Json::as_str)
                .map(|s| Self::Markup(s.to_owned())),
            _ => None,
        }
    }
}

/// Messages by type, in the order the types were first used.
pub type Messages = Vec<(String, Vec<Message>)>;

fn messages_of(flashes: &Map<String, Json>) -> Messages {
    flashes
        .iter()
        .filter_map(|(k, v)| {
            let list: Vec<Message> = v
                .as_array()?
                .iter()
                .filter_map(Message::from_json)
                .collect();
            (!list.is_empty()).then(|| (k.clone(), list))
        })
        .collect()
}

/// The messenger of one session.
#[derive(Debug, Clone, Copy)]
pub struct Messenger<'a> {
    session: &'a Session,
}

impl<'a> Messenger<'a> {
    /// The messenger over a session's flash bag.
    pub fn new(session: &'a Session) -> Self {
        Self { session }
    }

    /// `addMessage($message, $type, $repeat)`: equal messages (same text,
    /// string or markup) are added once unless `repeat`.
    pub fn add_message(&self, message: Message, kind: &str, repeat: bool) {
        if !repeat && self.peek(kind).iter().any(|m| m.text() == message.text()) {
            return;
        }
        self.session.add_flash(kind, message.to_json());
    }

    /// `addStatus()`.
    pub fn add_status(&self, message: Message) {
        self.add_message(message, TYPE_STATUS, false);
    }

    /// `addError()`.
    pub fn add_error(&self, message: Message) {
        self.add_message(message, TYPE_ERROR, false);
    }

    /// `addWarning()`.
    pub fn add_warning(&self, message: Message) {
        self.add_message(message, TYPE_WARNING, false);
    }

    /// `messagesByType()` (`$flashBag->peek()`).
    pub fn peek(&self, kind: &str) -> Vec<Message> {
        messages_of(&self.session.flashes())
            .into_iter()
            .find(|(k, _)| k == kind)
            .map(|(_, l)| l)
            .unwrap_or_default()
    }

    /// `all()` (`$flashBag->peekAll()`).
    pub fn all(&self) -> Messages {
        messages_of(&self.session.flashes())
    }

    /// `deleteAll()` (`$flashBag->all()`): returns and removes all.
    pub fn delete_all(&self) -> Messages {
        messages_of(&self.session.take_flashes())
    }

    /// `deleteByType()`.
    pub fn delete_by_type(&self, kind: &str) -> Vec<Message> {
        let mut all = self.session.take_flashes();
        let taken = all.remove(kind);
        for (k, v) in all {
            if let Json::Array(list) = v {
                for m in list {
                    self.session.add_flash(&k, m);
                }
            }
        }
        taken
            .and_then(|v| {
                let mut m = Map::new();
                m.insert(kind.to_owned(), v);
                messages_of(&m).into_iter().next().map(|(_, l)| l)
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip_through_the_flash_bag() {
        let s = Session::default();
        let m = Messenger::new(&s);
        m.add_status(Message::Plain("Saved <b>".into()));
        m.add_status(Message::Plain("Saved <b>".into()));
        m.add_error(Message::Markup("Bad <em>x</em>".into()));
        m.add_message(Message::Plain("Saved <b>".into()), TYPE_STATUS, true);
        assert_eq!(m.peek(TYPE_STATUS).len(), 2);
        assert_eq!(m.all().len(), 2);
        assert_eq!(
            m.delete_by_type(TYPE_ERROR),
            vec![Message::Markup("Bad <em>x</em>".into())]
        );
        let all = m.delete_all();
        assert_eq!(
            all,
            vec![("status".into(), vec![Message::Plain("Saved <b>".into()); 2])]
        );
        assert!(m.all().is_empty());
    }
}
