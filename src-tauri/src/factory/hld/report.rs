//! The record of a check that an agent made (`HLI-hld-index.md` HLI-FR-PFNE).
//! Pure over the index and the store.

use crate::factory::FactoryError;

use super::index::HldIndex;
use super::store::{Check, CheckFinding, HldStore};

/// HLI-FR-PFNE: record a check of `scope`, or of the whole HLD with none. The
/// findings and the section versions inside the scope are replaced, and the
/// others are kept. A finding whose part matches no part refuses the whole
/// check (FTL-FR-RMNT).
pub fn record(
    store: &mut HldStore,
    index: &HldIndex,
    scope: Option<&str>,
    findings: Vec<CheckFinding>,
    now: &str,
) -> Result<(), FactoryError> {
    let scope = match scope {
        Some(name) => Some(index.resolve(name).ok_or_else(FactoryError::unknown_feature)?),
        None => None,
    };
    if let Some(finding) = findings.iter().find(|f| index.resolve(&f.part).is_none()) {
        return Err(FactoryError::unknown_finding_part(&finding.part));
    }
    let inside = |name: &str| match scope {
        None => true,
        Some((file, held)) => {
            index.resolve(name).is_some_and(|(f, part)| f.path == file.path && held.holds(part))
        }
    };
    let mut check: Check = store.check.take().unwrap_or_default();
    check.at = now.to_string();
    check.whole |= scope.is_none();
    check.findings.retain(|f| !inside(&f.part));
    check.findings.extend(findings);
    check.sections.retain(|name, _| !inside(name));
    for (_, part) in index.parts().filter(|(_, p)| p.level.is_some() && inside(&p.key)) {
        check.sections.insert(part.key.clone(), part.own_hash.clone());
    }
    store.check = Some(check);
    Ok(())
}
