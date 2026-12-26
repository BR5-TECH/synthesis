//! FTL-FR-PXOO, FDS-FR-ORXA, RCN-FR-TQFI: the text of one HLD feature. The
//! HLD files are not source code, so a Factory agent reads them.

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::fs::RootFs;
use crate::project_settings::factory_settings::FactorySettingsRecord;

use super::hld::index::read_index;
use super::hld::parse;

/// One HLD feature with its text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldFeatureText {
    pub id: String,
    pub title: String,
    pub capability: Option<String>,
    pub path: String,
    pub text: String,
    pub text_hash: String,
}

/// The feature `feature_id` of the HLD files of `record`, or `None` where no
/// HLD file holds it.
pub fn feature_of(
    root: &RootFs,
    record: &FactorySettingsRecord,
    feature_id: &str,
) -> Option<HldFeatureText> {
    let (index, _) = read_index(root, record);
    let (file, feature) = index.feature(feature_id)?;
    let source = root.read_text(&file.path).ok()?;
    let text = parse::feature_text(&source, feature_id)?;
    Some(HldFeatureText {
        id: feature.id.clone(),
        title: feature.title.clone(),
        capability: feature.capability.clone(),
        path: file.path.clone(),
        text,
        text_hash: feature.text_hash.clone(),
    })
}

/// The title and the text of the feature `feature_id` of the open project.
pub fn feature_text<R: Runtime>(app: &AppHandle<R>, feature_id: &str) -> Option<(String, String)> {
    let root = super::settings::project_root(app).ok()?;
    let record = super::settings::read_record(&root).ok()?;
    feature_of(&root, &record, feature_id).map(|f| (f.title, f.text))
}

/// PCP-FR-BITD: whether `path` names an HLD file of the project in `root`.
pub fn is_hld_file(root: &RootFs, path: &str) -> bool {
    super::settings::read_record(root).is_ok_and(|record| {
        super::hld::index::hld_paths(root, &record).iter().any(|file| file == path)
    })
}

/// PPC-FR-XQMG: the HLD files of the open project.
pub fn hld_files<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    let Ok(root) = super::settings::project_root(app) else { return Vec::new() };
    let Ok(record) = super::settings::read_record(&root) else { return Vec::new() };
    super::hld::index::hld_paths(&root, &record)
}
