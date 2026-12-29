//! Who did something (`ACI-actor-identity.md`): one form for a person, an agent, and
//! the application. The core alone makes an actor (ACI-FR-GRYU). No argument of a tool
//! and no input of a command holds one.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};

use crate::agents::AgentIdentity;
use crate::comments::{participant_for_slot, Participant};
use crate::global_settings::GlobalSettingsStore;
use crate::project::OpenProject as _;

/// ACI-FR-BKOI.
const LOCAL_ID: &str = "local";
/// ACI-FR-VLMF.
const APPLICATION_ID: &str = "synthesis";

/// ACI-FR-OIOC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    Person,
    Agent,
    Application,
}

/// ACI-FR-OIOC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Actor {
    pub kind: ActorKind,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// ACI-FR-SYSQ: a file of an import says so, and nobody checked it here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub claimed: bool,
}

impl Actor {
    fn new(kind: ActorKind, id: impl Into<String>, name: impl Into<String>) -> Actor {
        Actor { kind, id: id.into(), name: name.into(), model: None, claimed: false }
    }

    /// ACI-FR-NMGN.
    pub fn agent(identity: &AgentIdentity, name: &str, model: Option<&str>) -> Actor {
        let model = model.filter(|model| !model.is_empty()).map(str::to_string);
        Actor { model, ..Actor::new(ActorKind::Agent, identity.as_str(), name) }
    }

    /// ACI-FR-VLMF.
    pub fn application() -> Actor {
        Actor::new(ActorKind::Application, APPLICATION_ID, "Synthesis")
    }

    /// ACI-FR-TMRM, ACI-FR-SYSQ.
    pub fn is_same(&self, other: &Actor) -> bool {
        (self.kind, &self.id, self.claimed) == (other.kind, &other.id, other.claimed)
    }

    pub fn is_person(&self) -> bool {
        self.kind == ActorKind::Person
    }

    /// ACI-FR-BKOI, ACI-FR-ICXK: this actor as a surface and an export show it now.
    /// The stored record does not change.
    pub fn shown_as(self, present: Option<&Actor>) -> Actor {
        let Some(present) = present.filter(|_| self.is_person() && !self.claimed) else {
            return self;
        };
        match self.id == LOCAL_ID || self.id == format!("@{}", present.name) {
            true => present.clone(),
            false => self,
        }
    }
}

/// `person_of(participant)`: ACI-FR-HTJT, ACI-FR-ICXK, ACI-FR-BKOI. `None` for an
/// agent. It holds no email address (ACI-FR-PUPF).
pub fn person_of(participant: &Participant) -> Option<Actor> {
    let Participant::Human { login, display_name, account_id, .. } = participant else {
        return None;
    };
    Some(match (login.as_str(), account_id) {
        ("", _) => Actor::new(ActorKind::Person, LOCAL_ID, display_name.as_deref().unwrap_or("Me")),
        (login, Some(id)) => Actor::new(ActorKind::Person, id, login),
        (login, None) => Actor::new(ActorKind::Person, format!("@{login}"), login),
    })
}

/// ACI-FR-MCWA: who works in the open project now. `None` where the identity can not
/// be told, and the record is then written with nobody.
pub fn present_person<R: Runtime>(app: &AppHandle<R>) -> Option<Actor> {
    let store = app.try_state::<GlobalSettingsStore>()?;
    let slot = app.open_project_state().map(|project| project.slot_key()).unwrap_or_default();
    let participant = participant_for_slot(&store, &slot).ok()?;
    crate::github_tokens::number_account_later(app, &store, &slot);
    person_of(&participant)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn human(login: &str, account_id: Option<&str>) -> Participant {
        let (login, account_id) = (login.to_string(), account_id.map(str::to_string));
        Participant::Human { login, display_name: None, email: Some("a@b.c".into()), account_id }
    }

    // ACI-FR-OIOC, ACI-FR-PUPF, ACI-FR-HTJT, ACI-FR-ICXK, ACI-FR-BKOI.
    #[test]
    fn a_person_is_an_account_a_login_or_the_local_participant() {
        for (name, participant, id, shown) in [
            ("an account", human("ann", Some("github.com/7")), "github.com/7", "ann"),
            ("an earlier line", human("ann", None), "@ann", "ann"),
            ("no token", Participant::local_human(), "local", "Me"),
        ] {
            let person = person_of(&participant).expect(name);
            assert_eq!((person.id.as_str(), person.name.as_str()), (id, shown), "{name}");
            let stored = serde_json::to_string(&person).unwrap();
            assert!(!stored.contains("a@b.c"), "{name}: {stored}");
        }
        assert_eq!(person_of(&Participant::synthesis()), None);
    }

    // ACI-FR-TMRM, ACI-FR-SYSQ, ACI-FR-ICXK, ACI-FR-BKOI.
    #[test]
    fn who_is_the_same_and_who_is_shown() {
        let now = person_of(&human("ann-new", Some("github.com/7"))).unwrap();
        let before = person_of(&human("ann", Some("github.com/7"))).unwrap();
        let claimed = Actor { claimed: true, ..now.clone() };
        assert!(now.is_same(&before), "a login can change");
        assert!(!now.is_same(&claimed), "a file can claim any id");
        let local = person_of(&Participant::local_human()).unwrap();
        let by_login = person_of(&human("ann-new", None)).unwrap();
        let other = person_of(&human("ben", None)).unwrap();
        for (name, actor, shown) in [
            ("the local participant", local.clone(), &now),
            ("a line with the login alone", by_login, &now),
            ("another person", other.clone(), &other),
            (
                "a claim",
                Actor { claimed: true, ..local.clone() },
                &Actor { claimed: true, ..local.clone() },
            ),
        ] {
            assert_eq!(actor.shown_as(Some(&now)), *shown, "{name}");
        }
        assert_eq!(local.clone().shown_as(None), local);
    }
}
