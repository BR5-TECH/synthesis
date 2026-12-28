//! The smallest parts of a file that have one value for a person
//! (`CFR-synthesis-conflicts.md` CFR-FR-MXDS), and what two sides made of them.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::text::Span;

/// What a piece is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PieceKind {
    /// One value of a record or of an item.
    Value,
    /// A passage of a text, or one long text of a record.
    Text,
    /// Where a thing stands: the parent of an item, or the folder of a task.
    Place,
    /// Whether a thing is there.
    Presence,
    /// Relations that cannot stay together.
    Links,
    Image,
    /// All edits of a task that the other side implemented.
    Edits,
    /// A whole file.
    File,
}

/// One piece of a unit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Piece {
    pub kind: PieceKind,
    /// Names the piece in its file: the path of a key, or the list, the id, and the
    /// field of a plan entry.
    pub key: Vec<String>,
    /// A passage: the text that it was found in, and its lines there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passage: Option<Place>,
}

/// Where a passage stood when it was found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub text: String,
    pub span: Span,
}

impl Piece {
    pub fn new(kind: PieceKind, key: &[&str]) -> Piece {
        Piece { kind, key: key.iter().map(|part| part.to_string()).collect(), passage: None }
    }

    /// Whether two pieces are one place of one file.
    pub fn same_place(&self, other: &Piece) -> bool {
        self.key == other.key && self.passage == other.passage
    }
}

/// A piece with two values. `None` is a side that does not have it.
#[derive(Clone, Debug, PartialEq)]
pub struct Clash {
    pub piece: Piece,
    pub before: Option<Value>,
    pub here: Option<Value>,
    pub there: Option<Value>,
}

/// A joined file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Joined {
    pub text: String,
    pub clashes: Vec<Clash>,
    /// How many pieces one side alone changed.
    pub fitted: usize,
}

impl Joined {
    /// CFR-FR-GNVQ: the same join, where a piece with two values keeps the one of
    /// this computer. The caller gives the two sides in the other order.
    pub fn swapped(mut self) -> Joined {
        for clash in &mut self.clashes {
            std::mem::swap(&mut clash.here, &mut clash.there);
        }
        self
    }
}

/// What the three sides have for one piece, and what the join makes of it.
pub enum Outcome {
    /// One value for both.
    Same,
    Here,
    There,
    Clash,
}

/// CFR-FR-MXDS: the rule for one piece.
pub fn outcome<T: PartialEq>(before: &T, here: &T, there: &T) -> Outcome {
    if here == there {
        Outcome::Same
    } else if there == before {
        Outcome::Here
    } else if here == before {
        Outcome::There
    } else {
        Outcome::Clash
    }
}

/// A list of ids or paths: what is in both, and what each side added.
pub fn set<T: PartialEq + Clone>(before: &[T], here: &[T], there: &[T]) -> Vec<T> {
    let kept = here.iter().filter(|v| there.contains(v) || !before.contains(v));
    let added = there.iter().filter(|v| !here.contains(v) && !before.contains(v));
    kept.chain(added).cloned().collect()
}

/// CFR-FR-KNXU: two versions of a text inside a record. `None` where a passage
/// has two versions.
pub fn long_text(before: Option<&str>, here: &str, there: &str) -> Option<String> {
    let long = |text: &str| text.trim_end().contains('\n');
    if !long(here) && !long(there) {
        return None;
    }
    let joined = super::text::join(before?, here, there);
    joined.passages.is_empty().then_some(joined.text)
}
