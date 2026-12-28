//! The VM sizes of a project (MSZ-FR-UGBM, PSS-FR-HGLC): one for each provider
//! that makes VMs, in place of the size of the provider.
//!
//! Project-local, with the price that the author confirmed. The section has the
//! provider id as its key, so it does not depend on how a project chooses its
//! provider.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};

use super::{load_local, update_local};
use crate::compute::provider::PriceQuote;
use crate::compute::registry::ProviderRecord;
use crate::compute::size::{checked, MachineSize, SizeQuote};
use crate::compute::{ComputeError, ERR_PROVIDER_MISSING, ERR_SPEND, ERR_STORE};
use crate::global_settings::GlobalSettingsStore;
use crate::logging::{self, Domain, BUFFER};
use crate::project::ProjectState;

const SIZES_KEY: &str = "machine_sizes";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    size: MachineSize,
    /// MSZ-FR-HGMG: the quote that the author confirmed.
    #[serde(flatten)]
    quoted: SizeQuote,
}

/// MSZ-FR-ELES: whether the quote is for this size of the provider as it is.
fn is_for(quoted: &SizeQuote, provider: &ProviderRecord, size: &MachineSize) -> bool {
    quoted.terms == provider.clone().with_size(size.clone()).spend_terms()
}

/// What a surface shows of the size of a project.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSize {
    /// `None` where the stored size is damaged.
    pub size: Option<MachineSize>,
    pub price: Option<PriceQuote>,
    pub architecture: Option<String>,
    pub extra_cost: bool,
    /// The price is for the settings that the provider has now.
    pub confirmed: bool,
}

/// The stored size. MSZ-FR-DVFO: `Some(None)` is a damaged one.
fn stored(root: &crate::fs::RootFs, provider: &ProviderRecord) -> Option<Option<Entry>> {
    let local = load_local(root);
    let section = local.get(SIZES_KEY)?;
    let value = match section.as_table() {
        Some(sizes) => sizes.get(&provider.id)?.clone(),
        None => return Some(None),
    };
    let entry = value.try_into::<Entry>().ok();
    let entry = entry.filter(|entry| checked(provider.kind, &entry.size).is_ok());
    if entry.is_none() {
        logging::log_warn(
            &logging::Unpublished,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "machine size of the project is damaged",
            crate::log_fields! { "provider_id" => provider.id.as_str() },
        );
    }
    Some(entry)
}

/// The provider with the size that the project gives its VMs.
pub fn apply(root: &crate::fs::RootFs, provider: ProviderRecord) -> ProviderRecord {
    if !provider.kind.provisions() {
        return provider;
    }
    let Some(entry) = stored(root, &provider) else {
        return provider;
    };
    let provider = ProviderRecord { sized_by_project: true, ..provider };
    let Some(entry) = entry else {
        return ProviderRecord { confirmed_price: None, ..provider };
    };
    let confirmed = is_for(&entry.quoted, &provider, &entry.size);
    let quote = entry.quoted.quote;
    ProviderRecord {
        architecture: quote.architecture,
        confirmed_price: confirmed.then_some(quote.price),
        ..provider.with_size(entry.size)
    }
}

fn shown(root: &crate::fs::RootFs, provider: &ProviderRecord) -> Option<ProjectSize> {
    let entry = stored(root, provider)?;
    Some(entry.map_or_else(ProjectSize::default, |entry| ProjectSize {
        confirmed: is_for(&entry.quoted, provider, &entry.size),
        size: Some(entry.size),
        price: Some(entry.quoted.quote.price),
        architecture: entry.quoted.quote.architecture,
        extra_cost: entry.quoted.quote.extra_cost,
    }))
}

/// MSZ-FR-HGMG: a size with its price, or the size of the provider again.
pub(crate) fn write(
    root: &crate::fs::RootFs,
    provider: &ProviderRecord,
    size: Option<MachineSize>,
    quote: Option<SizeQuote>,
) -> Result<(), ComputeError> {
    let failed = |error: String| ComputeError::new(ERR_STORE, error);
    let entry = match (size, quote) {
        (None, _) => None,
        (Some(_), None) => {
            return Err(ComputeError::new(ERR_SPEND, "Check the price of this size first."))
        }
        (Some(size), Some(quote)) => {
            let size = checked(provider.kind, &size)?;
            if !is_for(&quote, provider, &size) {
                return Err(ComputeError::new(
                    ERR_SPEND,
                    "This price is for another size, or the provider changed. Check the price again.",
                ));
            }
            let entry = Entry { size, quoted: quote };
            Some(toml::Value::try_from(entry).map_err(|error| failed(error.to_string()))?)
        }
    };
    update_local(root, |config| {
        let section =
            config.entry(SIZES_KEY).or_insert_with(|| toml::Value::Table(toml::Table::new()));
        if !section.is_table() {
            *section = toml::Value::Table(toml::Table::new());
        }
        if let Some(sizes) = section.as_table_mut() {
            match entry {
                Some(entry) => sizes.insert(provider.id.clone(), entry),
                None => sizes.remove(&provider.id),
            };
        }
        Ok(())
    })
    .map_err(failed)
}

fn provider_of<R: Runtime>(app: &AppHandle<R>, id: &str) -> Result<ProviderRecord, ComputeError> {
    let providers = match app.try_state::<GlobalSettingsStore>() {
        Some(store) => store.load_compute_providers(),
        None => Ok(Vec::new()),
    };
    let providers = providers.map_err(|error| ComputeError::new(ERR_STORE, error))?;
    providers.into_iter().find(|provider| provider.id == id).ok_or_else(|| {
        ComputeError::new(
            ERR_PROVIDER_MISSING,
            "This compute provider is not in Settings → Machines → Compute.",
        )
    })
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_machine_size<R: Runtime>(
    provider_id: String,
    app: AppHandle<R>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Option<ProjectSize>, String> {
    let root = project.require_root()?;
    let provider = provider_of(&app, &provider_id).map_err(|error| error.wire())?;
    Ok(shown(&root, &provider))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_machine_size<R: Runtime>(
    provider_id: String,
    size: Option<MachineSize>,
    quote: Option<SizeQuote>,
    app: AppHandle<R>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Option<ProjectSize>, String> {
    let root = project.require_root()?;
    let own_size = size.is_some();
    let saved = provider_of(&app, &provider_id).and_then(|provider| {
        write(&root, &provider, size, quote)?;
        Ok(shown(&root, &provider))
    });
    let code = saved.as_ref().err().map_or("ok", |error| error.code);
    logging::log_info(
        &app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "machine size of the project save",
        crate::log_fields! { "own_size" => own_size, "outcome" => code },
    );
    if saved.is_ok() {
        // EXP-FR-REFS: a confirmed size makes the provider an executor again.
        if let Some(manager) = crate::compute::commands::manager(&app) {
            manager.aside.correct(&provider_id, Some(&project.slot_key()));
        }
        crate::compute::commands::announce(&app);
        crate::graduation::offer_all(&app);
    }
    saved.map_err(|error| error.wire())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute::provider::Quote;
    use crate::compute::registry::ProviderKind;
    use crate::compute::size::DiskSize;

    fn provider(id: &str) -> ProviderRecord {
        let record = ProviderRecord {
            id: id.to_string(),
            kind: ProviderKind::Aws,
            server_type: "m7i-flex.xlarge".to_string(),
            location: "us-east-1".to_string(),
            architecture: Some("amd64".to_string()),
            confirmed_price: Some(price(0.2)),
            ..Default::default()
        };
        record.settled()
    }

    fn price(hourly: f64) -> PriceQuote {
        PriceQuote { hourly, currency: "USD".to_string() }
    }

    // MSZ-FR-UGBM, MSZ-FR-HGMG, MSZ-FR-ELES, MSZ-FR-DVFO, PSS-FR-HGLC: a new VM
    // has the size and the price of the project while the provider has the same
    // terms. A damaged size is not the size of the provider.
    #[test]
    fn a_project_gives_its_vms_a_size_with_its_own_price() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::fs::RootFs::for_root(dir.path());
        let (one, two) = (provider("cp-1"), provider("cp-2"));
        assert_eq!((apply(&root, one.clone()), shown(&root, &one)), (one.clone(), None));

        let disk = DiskSize { gb: 200, iops: Some(6_000), throughput_mib: None };
        let size = MachineSize { server_type: "c8g.8xlarge".to_string(), disk: Some(disk) };
        let architecture = Some("arm64".to_string());
        let quote = Quote { price: price(1.5), architecture, extra_cost: true };
        let terms = one.clone().with_size(size.clone()).spend_terms();
        let quote = SizeQuote { quote, terms };
        write(&root, &one, Some(size.clone()), Some(quote.clone())).unwrap();
        write(&root, &two, Some(size.clone()), Some(quote.clone())).unwrap();
        let sized = apply(&root, one.clone());
        assert_eq!((sized.size(), sized.confirmed_price), (size.clone(), Some(price(1.5))));
        assert_eq!(sized.architecture.as_deref(), Some("arm64"));
        let view = shown(&root, &one).unwrap();
        assert!(view.confirmed && view.extra_cost && view.size.as_ref() == Some(&size));

        // The provider changed after the confirmation.
        let moved = ProviderRecord { location: "eu-west-1".to_string(), ..one.clone() };
        let sized = apply(&root, moved.clone());
        assert_eq!((sized.size(), sized.confirmed_price), (size.clone(), None));
        assert!(sized.sized_by_project && !shown(&root, &moved).unwrap().confirmed);

        let other_disk = |gb| MachineSize { disk: Some(DiskSize { gb, ..disk }), ..size.clone() };
        let (bad, larger) = (other_disk(1), other_disk(300));
        // MSZ-FR-HGMG: a price of another size, or of an earlier provider.
        for (provider, size) in [(&one, &larger), (&moved, &size)] {
            let old = write(&root, provider, Some(size.clone()), Some(quote.clone()));
            assert_eq!(old.unwrap_err().code, ERR_SPEND);
        }
        assert!(write(&root, &one, Some(bad), Some(quote)).is_err());
        let no_price = write(&root, &one, Some(MachineSize::default()), None).unwrap_err();
        assert_eq!(no_price.code, ERR_SPEND);
        assert_eq!(apply(&root, one.clone()).size(), size, "a refusal stores nothing");
        write(&root, &one, None, None).unwrap();
        assert_eq!(apply(&root, one.clone()), one);
        assert_eq!(apply(&root, two.clone()).size(), size, "the other entry stays");

        let local = dir.path().join(".synthesis/local.toml");
        for damage in [
            "machine_sizes = 1\n".to_string(),
            "[machine_sizes.cp-2]\nsize = 1\n".to_string(),
            std::fs::read_to_string(&local).unwrap().replace("gb = 200", "gb = 1"),
        ] {
            std::fs::write(&local, &damage).unwrap();
            let sized = apply(&root, two.clone());
            assert!(sized.confirmed_price.is_none() && sized.sized_by_project, "{damage}");
            assert_eq!(shown(&root, &two), Some(ProjectSize::default()), "{damage}");
        }
    }
}
