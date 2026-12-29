//! An actor as OKF writes it (OKF-FR-IQCV, OKF-FR-LTDA).

use yaml_serde::{Mapping, Value};

use super::OWN_KEYS;
use crate::actors::{Actor, ActorKind};
use crate::agents::AgentIdentity;

/// OKF-FR-BDEY: a writer that nobody recorded.
pub(super) const NOT_RECORDED: &str = "unknown:not-recorded";
/// A name goes into the prompt of an agent, so a file can not put a text there.
const NAME_CHARS: usize = 60;
const ID_CHARS: usize = 200;

pub(super) fn own(key: &str) -> Value {
    Value::String(format!("{OWN_KEYS}{key}"))
}

fn one_line(text: &str, most: usize) -> String {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control());
    let line = words.filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    line.chars().take(most).collect()
}

/// OKF-FR-IQCV: the text of the `by` of an actor.
fn text_of(actor: &Actor) -> String {
    match actor.kind {
        ActorKind::Person => format!("human:{}", actor.id),
        ActorKind::Application => format!("process:{}", actor.id),
        ActorKind::Agent if AgentIdentity::parse(&actor.id).is_some() => {
            format!("agent:{}", actor.id)
        }
        // OKF-FR-LTDA: the form of another tool, as its file had it.
        ActorKind::Agent => actor.id.clone(),
    }
}

/// Put an actor under `key` of a mapping, with its name and its model beside it.
pub(super) fn put(into: &mut Mapping, key: &str, actor: Option<&Actor>) {
    let text = actor.map_or(NOT_RECORDED.to_string(), text_of);
    into.insert(key.into(), text.into());
    let Some(actor) = actor else { return };
    if actor.name != actor.id {
        into.insert(own("name"), actor.name.clone().into());
    }
    // OKF-FR-IQCV: an earlier file said so, and nobody checked it here.
    if actor.claimed {
        into.insert(own("claimed"), true.into());
    }
    if let Some(model) = &actor.model {
        into.insert(own("model"), model.clone().into());
    }
}

/// The actor under `key` of a mapping. Each one is claimed (OKF-FR-LTDA).
pub(super) fn take(from: &Mapping, key: &str) -> Option<Actor> {
    let text = one_line(from.get(key)?.as_str()?, ID_CHARS);
    if text.is_empty() || text == NOT_RECORDED {
        return None;
    }
    let (kind, id) = match text.split_once(':') {
        Some(("human", id)) => (ActorKind::Person, id.to_string()),
        Some(("agent", id)) if AgentIdentity::parse(id).is_some() => {
            (ActorKind::Agent, id.to_string())
        }
        Some(("process", "synthesis")) => (ActorKind::Application, "synthesis".to_string()),
        _ => (ActorKind::Agent, text.clone()),
    };
    if id.is_empty() {
        return None;
    }
    let own_text = |key: &str| from.get(own(key)).and_then(Value::as_str);
    let name = own_text("name").map(|name| one_line(name, NAME_CHARS));
    let name = name.filter(|name| !name.is_empty()).unwrap_or_else(|| one_line(&id, NAME_CHARS));
    let model = own_text("model").map(|model| one_line(model, NAME_CHARS));
    Some(Actor { kind, id, name, model, claimed: true })
}
