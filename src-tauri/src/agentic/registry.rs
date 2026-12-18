//! The read and the write of the agentic registry through this module
//! (AIC-FR-ZQPD).
//!
//! A registry entry stored under a vendor id that this build does not
//! support, such as a retired API vendor, is dropped on read, and its vault
//! path is removed by the next write.

use super::*;

/// AIC-FR-ZQPD: the stored records of supported vendors, and the active
/// vendor where it is one of them.
pub fn load_registry(
    store: &GlobalSettingsStore,
) -> Result<(Vec<AgenticRecord>, Option<String>), String> {
    let (records, active) = store.load_agentic_registry()?;
    let records = records.into_iter().filter(|r| vendor_descriptor(&r.vendor).is_some()).collect();
    let active = active.filter(|vendor| vendor_descriptor(vendor).is_some());
    Ok((records, active))
}

/// AIC-FR-ZQPD: write the registry. The vault path of every stored entry of
/// an unsupported vendor is removed first. Where the vault cannot answer, the
/// entry stays stored, so the next write tries again and no secret is left
/// without a record.
pub fn save_registry(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    mut records: Vec<AgenticRecord>,
    active: Option<String>,
) -> Result<(), String> {
    let (stored, _) = store.load_agentic_registry()?;
    for dropped in stored.into_iter().filter(|r| vendor_descriptor(&r.vendor).is_none()) {
        if ai.secrets.delete(&dropped.vendor).is_err() {
            logging::log_warn(
                &logging::Unpublished,
                &logging::BUFFER,
                &[Domain::Ai],
                "retired agentic entry kept: the vault did not answer",
                log_fields! { "outcome" => ERR_KEYCHAIN_UNAVAILABLE },
            );
            records.push(dropped);
        }
    }
    store.save_agentic_registry(records, active)
}
