//! Who stands behind an entry (MEM-FR-VPLM to MEM-FR-LXRF): the people that it
//! rests on, its writer, and its checks.

use serde::{Deserialize, Serialize};

use super::model::{Actor, MemoryEntry};

/// MEM-FR-VPLM: a person whose words or decision the entry rests on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub actor: Actor,
    pub at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_id: Option<String>,
}

/// MEM-FR-DIZR. The actor is `None` where nobody is recorded (ACI-FR-HRKN).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    #[serde(default)]
    pub actor: Option<Actor>,
    pub at: String,
}

/// MEM-FR-KEQC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub actor: Actor,
    pub at: String,
}

/// MEM-FR-RNVR.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    #[serde(default)]
    pub by: Option<Actor>,
    pub at: String,
    pub import_id: String,
}

/// What a file of an import holds and the memory has no field for (`OKF-okf-exchange.md`
/// OKF-FR-PWLO, OKF-FR-GSJP).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Foreign {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub of_type: Option<String>,
    #[serde(skip_serializing_if = "serde_json::Map::is_empty")]
    pub keys: serde_json::Map<String, serde_json::Value>,
}

// The numbers of a JSON file hold no NaN, so each value is equal to itself.
impl Eq for Foreign {}

impl Foreign {
    fn is_empty(&self) -> bool {
        *self == Foreign::default()
    }
}

/// The parts of an entry that a build before them did not write. Each one has a default,
/// so an entry of an earlier build stays readable (MEM-FR-YNEV).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct More {
    pub tags: Vec<String>,
    /// MEM-FR-WZXS: from then on somebody must look at the entry again.
    pub check_at: Option<String>,
    pub people: Vec<Person>,
    pub writer: Option<Written>,
    pub checks: Vec<Check>,
    pub imported: Option<Imported>,
    #[serde(skip_serializing_if = "Foreign::is_empty")]
    pub foreign: Foreign,
}

/// MEM-FR-LLOI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    None,
    Agent,
    Person,
}

impl More {
    /// MEM-FR-LLOI: whether a check is about the present text, and was made here.
    pub fn counts(&self, check: &Check) -> bool {
        let of_this_text = self.writer.as_ref().is_none_or(|writer| check.at >= writer.at);
        of_this_text && !check.actor.claimed
    }

    fn counting(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter().filter(|check| self.counts(check))
    }

    /// The check that gives the trust: the newest one of a person, else the newest one.
    pub fn trusted(&self) -> Option<&Check> {
        self.counting().max_by_key(|check| (check.actor.is_person(), &check.at))
    }

    pub fn trust(&self) -> Trust {
        match self.trusted().map(|check| check.actor.is_person()) {
            None => Trust::None,
            Some(true) => Trust::Person,
            Some(false) => Trust::Agent,
        }
    }

    /// MEM-FR-KEQC: the newest check of each actor. A check of nobody is none.
    pub fn add_check(&mut self, actor: Option<Actor>, at: &str) {
        let Some(actor) = actor else { return };
        self.checks.retain(|check| !check.actor.is_same(&actor));
        self.checks.push(Check { actor, at: at.to_string() });
    }

    /// MEM-FR-NEAS: each person one time, with the newest place of its words.
    pub fn add_people(&mut self, people: impl IntoIterator<Item = Person>) {
        for person in people {
            match self.people.iter_mut().find(|known| known.actor.is_same(&person.actor)) {
                Some(known) if known.at < person.at => *known = person,
                Some(_) => {}
                None => self.people.push(person),
            }
        }
    }

    /// ACI-FR-BKOI: the persons as they are shown now.
    pub fn shown_to(mut self, present: Option<&Actor>) -> More {
        let show = |actor: &mut Actor| *actor = actor.clone().shown_as(present);
        self.people.iter_mut().for_each(|person| show(&mut person.actor));
        self.checks.iter_mut().for_each(|check| show(&mut check.actor));
        self.writer.iter_mut().filter_map(|w| w.actor.as_mut()).for_each(show);
        self.imported.iter_mut().filter_map(|i| i.by.as_mut()).for_each(show);
        // `Me` and the account of the same person are one name now.
        let people = std::mem::take(&mut self.people);
        self.add_people(people);
        let mut checks = std::mem::take(&mut self.checks);
        checks.sort_by(|a, b| a.at.cmp(&b.at));
        for check in checks {
            self.add_check(Some(check.actor), &check.at);
        }
        self
    }
}

impl MemoryEntry {
    /// MEM-FR-LXRF: this entry with the instant of its last confirmation.
    pub fn settled(mut self) -> MemoryEntry {
        let newest = self.more.counting().map(|check| check.at.clone()).max();
        let written = self.more.writer.as_ref().map(|writer| writer.at.clone());
        if let Some(at) = newest.or(written) {
            self.confirmed_at = at;
        }
        self
    }

    /// MEM-FR-WZXS.
    pub fn is_due(&self, now: &str) -> bool {
        self.is_active() && self.more.check_at.as_deref().is_some_and(|at| at <= now)
    }
}
