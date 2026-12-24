//! The stream folders on the hosts of the author. A VM goes with its stream,
//! but a host stays, so the application removes the folder there
//! (REX-FR-LKAA).

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::manager::ComputeManager;
use super::registry::ProviderRecord;
use super::shell::{self, quote, Input};
use super::ComputeError;

const REMOVE_LIMIT: Duration = Duration::from_secs(120);

/// One stream folder on one host.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HostFolder {
    pub provider_id: String,
    pub project_key: String,
    pub stream_key: String,
    pub path: String,
    /// The stream ended, and the host did not remove the folder yet.
    pub ended: bool,
}

impl HostFolder {
    fn same_place(&self, other: &HostFolder) -> bool {
        self.provider_id == other.provider_id && self.path == other.path
    }
}

impl ComputeManager {
    /// Record that a turn of a stream uses a folder on a host.
    pub fn note_host_folder(&self, folder: HostFolder) -> Result<(), ComputeError> {
        self.ledger.change(|data| {
            data.folders.retain(|held| !held.same_place(&folder));
            data.folders.push(folder);
        })
    }

    /// Remove the folders of a stream that ended.
    pub async fn end_host_folders(
        &self,
        providers: &[ProviderRecord],
        project_key: &str,
        stream_key: &str,
    ) {
        let _ = self.ledger.change(|data| {
            for folder in &mut data.folders {
                folder.ended |=
                    folder.project_key == project_key && folder.stream_key == stream_key;
            }
        });
        self.remove_ended_folders(providers).await;
    }

    /// Try each removal that is due. A folder whose host does not answer keeps
    /// its record, so it is tried again.
    pub async fn remove_ended_folders(&self, providers: &[ProviderRecord]) {
        for folder in self.ledger.read().folders.into_iter().filter(|f| f.ended) {
            // With no provider there is no way to the host.
            let removed = match providers.iter().find(|p| p.id == folder.provider_id) {
                None => true,
                Some(provider) => {
                    let script = format!("rm -rf -- {}", quote(&folder.path));
                    let asked = async {
                        let target = self.host_target(provider)?;
                        let shell = self.connector.connect(&target).await?;
                        shell::check(shell.as_ref(), &script, Input::None, "stream folder").await
                    };
                    let done = tokio::time::timeout(REMOVE_LIMIT, asked).await;
                    matches!(done, Ok(Ok(_)))
                }
            };
            crate::logging::log_info(
                &crate::logging::Unpublished,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend, crate::logging::Domain::Remote],
                "compute stream folder removal",
                crate::log_fields! { "provider" => folder.provider_id.as_str(), "removed" => removed },
            );
            if removed {
                let _ = self.ledger.change(|data| {
                    data.folders.retain(|held| !held.same_place(&folder));
                });
            }
        }
    }
}
