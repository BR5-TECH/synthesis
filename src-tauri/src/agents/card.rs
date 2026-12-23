//! The agent card of a persona (AGR-FR-KPNV and the requirements around it):
//! a name, a description, and skills. The conversation agent reads the cards to
//! choose who gets a delegated task.

use serde::{Deserialize, Serialize};

/// AGR-FR-HXCD: the limits of a card.
pub const MAX_NAME_CHARS: usize = 100;
pub const MAX_DESCRIPTION_CHARS: usize = 600;
pub const MAX_SKILLS: usize = 8;
pub const MAX_SKILL_NAME_CHARS: usize = 60;
pub const MAX_SKILL_DESCRIPTION_CHARS: usize = 200;

/// AGR-FR-HXCD: a draft card that breaks a limit.
pub const ERR_CARD_INVALID: &str = "card_invalid";

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct CardSkill {
    pub name: String,
    pub description: String,
}

/// The card as the agent record holds it. A card with no name is a record that
/// stores none. `skills` is an array of tables, so it stays last.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentCard {
    pub name: String,
    pub description: String,
    /// AGR-FR-JBEY: true when the author wrote this card.
    pub edited: bool,
    pub skills: Vec<CardSkill>,
}

/// The card a draft carries (AGR-FR-JBEY).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct CardDraft {
    pub name: String,
    pub description: String,
    pub skills: Vec<CardSkill>,
}

impl AgentCard {
    pub fn is_unset(&self) -> bool {
        self.name.is_empty()
    }
}

/// AGR-FR-QRUT: the card made from the nickname and the title.
pub fn fallback(nickname: &str, title: &str) -> AgentCard {
    let title = title.trim();
    let description = if title.is_empty() {
        format!("Conversation agent @{nickname}.")
    } else {
        title.to_string()
    };
    let skills = if title.is_empty() {
        Vec::new()
    } else {
        vec![CardSkill {
            name: cut(title, MAX_SKILL_NAME_CHARS),
            description: cut(title, MAX_SKILL_DESCRIPTION_CHARS),
        }]
    };
    AgentCard {
        name: cut(nickname, MAX_NAME_CHARS),
        description: cut(&description, MAX_DESCRIPTION_CHARS),
        edited: false,
        skills,
    }
}

/// AGR-FR-KPNV: the stored card, or the fallback where the record stores none.
pub fn effective(stored: AgentCard, nickname: &str, title: &str) -> AgentCard {
    if stored.is_unset() {
        fallback(nickname, title)
    } else {
        stored
    }
}

/// `text` cut to `limit` characters.
pub fn cut(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// AGR-FR-HXCD, AGR-FR-JBEY: the card an author wrote, trimmed and checked.
pub fn from_draft(draft: &CardDraft) -> Result<AgentCard, String> {
    let name = draft.name.trim();
    let description = draft.description.trim();
    let within = |text: &str, limit: usize| text.chars().count() <= limit;
    if name.is_empty()
        || !within(name, MAX_NAME_CHARS)
        || !within(description, MAX_DESCRIPTION_CHARS)
        || draft.skills.len() > MAX_SKILLS
    {
        return Err(ERR_CARD_INVALID.into());
    }
    let mut skills = Vec::with_capacity(draft.skills.len());
    for skill in &draft.skills {
        let skill_name = skill.name.trim();
        let skill_description = skill.description.trim();
        if skill_name.is_empty()
            || !within(skill_name, MAX_SKILL_NAME_CHARS)
            || !within(skill_description, MAX_SKILL_DESCRIPTION_CHARS)
        {
            return Err(ERR_CARD_INVALID.into());
        }
        skills.push(CardSkill {
            name: skill_name.to_string(),
            description: skill_description.to_string(),
        });
    }
    Ok(AgentCard {
        name: name.to_string(),
        description: description.to_string(),
        edited: true,
        skills,
    })
}

/// AGR-FR-HXCD: a generated reply read as a card, with each field cut to its
/// limit. `None` where the reply holds no JSON object with a description.
pub fn from_reply(nickname: &str, reply: &str) -> Option<AgentCard> {
    let start = reply.find('{')?;
    let end = reply.rfind('}')?;
    let value: serde_json::Value = serde_json::from_str(reply.get(start..=end)?).ok()?;
    let text = |v: &serde_json::Value, key: &str, limit: usize| {
        cut(v.get(key).and_then(|x| x.as_str()).unwrap_or("").trim(), limit)
    };
    let description = text(&value, "description", MAX_DESCRIPTION_CHARS);
    if description.is_empty() {
        return None;
    }
    let skills = value
        .get("skills")
        .and_then(|s| s.as_array())
        .into_iter()
        .flatten()
        .filter_map(|skill| {
            let name = text(skill, "name", MAX_SKILL_NAME_CHARS);
            (!name.is_empty()).then(|| CardSkill {
                name,
                description: text(skill, "description", MAX_SKILL_DESCRIPTION_CHARS),
            })
        })
        .take(MAX_SKILLS)
        .collect();
    Some(AgentCard { name: cut(nickname, MAX_NAME_CHARS), description, edited: false, skills })
}

#[cfg(test)]
mod tests {
    use super::*;

    // AGR-FR-KPNV, AGR-FR-QRUT: a record with no card reads as the card of the
    // nickname and the title, and a stored card stands.
    #[test]
    fn a_missing_card_reads_as_the_fallback_card() {
        let with_title = effective(AgentCard::default(), "arch", "Architect");
        assert_eq!(
            (with_title.name.as_str(), with_title.description.as_str()),
            ("arch", "Architect")
        );
        assert_eq!(with_title.skills.len(), 1);
        let bare = effective(AgentCard::default(), "sec", "  ");
        assert_eq!(bare.description, "Conversation agent @sec.");
        assert!(bare.skills.is_empty());
        let stored = AgentCard { name: "x".into(), ..AgentCard::default() };
        assert_eq!(effective(stored.clone(), "sec", ""), stored);
    }

    // AGR-FR-HXCD, AGR-FR-JBEY: an author card is trimmed and marked edited, and
    // each broken limit is refused.
    #[test]
    fn an_author_card_is_checked_against_its_limits() {
        let skill = |name: &str| CardSkill { name: name.into(), description: String::new() };
        let ok =
            CardDraft { name: " a ".into(), description: "d".into(), skills: vec![skill("s")] };
        let card = from_draft(&ok).unwrap();
        assert_eq!((card.name.as_str(), card.edited), ("a", true));
        for bad in [
            CardDraft { name: " ".into(), ..ok.clone() },
            CardDraft { name: "n".repeat(MAX_NAME_CHARS + 1), ..ok.clone() },
            CardDraft { description: "d".repeat(MAX_DESCRIPTION_CHARS + 1), ..ok.clone() },
            CardDraft { skills: vec![skill("s"); MAX_SKILLS + 1], ..ok.clone() },
            CardDraft { skills: vec![skill(" ")], ..ok.clone() },
        ] {
            assert_eq!(from_draft(&bad), Err(ERR_CARD_INVALID.to_string()));
        }
    }

    // AGR-FR-HXCD: a generated reply is read out of surrounding prose and cut to
    // the limits, and a reply with no description makes no card.
    #[test]
    fn a_generated_reply_is_cut_to_the_limits() {
        let reply = format!(
            "Here it is: {{\"description\":\"{}\",\"skills\":[{{\"name\":\"a\"}},{{\"name\":\"\"}}]}}",
            "d".repeat(MAX_DESCRIPTION_CHARS + 50)
        );
        let card = from_reply("arch", &reply).unwrap();
        assert_eq!(card.description.chars().count(), MAX_DESCRIPTION_CHARS);
        assert_eq!(card.skills.len(), 1);
        assert_eq!(card.name, "arch");
        assert!(!card.edited);
        for bad in ["no json", "{\"skills\":[]}", "{broken"] {
            assert_eq!(from_reply("arch", bad), None);
        }
    }
}
