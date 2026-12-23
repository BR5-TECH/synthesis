//! The plan catalog: the names that an edit of the plan accepts (PIR-FR-DFKG,
//! MPR-FR-CTLG).

use super::*;

/// One milestone of the plan catalog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CatalogMilestone {
    pub number: u64,
    pub title: String,
    /// `open` or `closed`.
    pub state: String,
}

/// What a plan can be changed to: the names that an edit accepts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PlanCatalog {
    /// Every milestone of the repository, open and closed.
    pub milestones: Vec<CatalogMilestone>,
    /// The issue Types the repository offers. Where that read fails, the Types
    /// that the plan issues carry.
    pub types: Vec<String>,
    /// The options of the Project `Status` field, in the order of the field.
    pub statuses: Vec<String>,
    /// The label names of the repository, or `None` where they cannot be read.
    pub labels: Option<Vec<String>>,
}

/// PIR-FR-DFKG: the catalog of the plan. The milestones and the Status options
/// come from the read cache. The Types and the labels come from one GitHub
/// read each. A label read that fails gives `labels: None`; a Type read that
/// fails gives the Types of the plan issues. It refuses where the plan itself
/// cannot be read.
pub async fn plan_catalog<R: Runtime>(app: AppHandle<R>) -> Result<PlanCatalog, DeliveryError> {
    source::off_thread(move || plan_catalog_blocking(&app)).await
}

/// MPR-FR-CTLG: one plan issue as a picker lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CatalogIssue {
    pub number: u64,
    pub title: String,
    /// The number of the parent issue, where the parent is in the repository.
    pub parent: Option<u64>,
}

/// MPR-FR-CTLG: the plan catalog with the plan issues, for the pickers of an
/// edit of a plan proposal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MapPlanCatalog {
    #[serde(flatten)]
    pub catalog: PlanCatalog,
    pub issues: Vec<CatalogIssue>,
    /// The logins that an issue can be assigned to, or `None` where they
    /// cannot be read.
    pub assignees: Option<Vec<String>>,
}

/// MPR-FR-CTLG, MPR-FR-EDVL: the plan issues, from the read cache. A parent that
/// an edit names must be one of them.
pub(crate) fn plan_issue_list<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<Vec<CatalogIssue>, DeliveryError> {
    let (_, read, built) = plan_of(app)?;
    Ok(plan_issues(&read, &built)
        .into_iter()
        .map(|(issue, _)| CatalogIssue {
            number: issue.number,
            title: issue.title.clone(),
            parent: own_parent(&read, issue),
        })
        .collect())
}

/// MPR-FR-CTLG: the assignable people. A read that fails gives `None`.
fn assignable_people<R: Runtime>(app: &AppHandle<R>) -> Option<Vec<String>> {
    let read = connect(app).and_then(|a| a.list_assignable().map_err(|c| github_error(&c)));
    read.map_err(|e| {
        let fields = crate::log_fields! { "code" => &e.code };
        log(app, LogLevel::Warn, "assignable people not read", fields);
    })
    .ok()
}

/// MPR-FR-CTLG: the plan catalog with the plan issues.
pub async fn map_plan_catalog<R: Runtime>(
    app: AppHandle<R>,
) -> Result<MapPlanCatalog, DeliveryError> {
    source::off_thread(move || {
        Ok(MapPlanCatalog {
            catalog: plan_catalog_blocking(&app)?,
            issues: plan_issue_list(&app)?,
            assignees: assignable_people(&app),
        })
    })
    .await
}

/// The catalog of the plan, on the thread of the caller (MPR-FR-EDVL).
pub(crate) fn plan_catalog_blocking<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<PlanCatalog, DeliveryError> {
    let started = Instant::now();
    let (_, read, built) = plan_of(app)?;
    let adapter = connect(app);
    let labels = match adapter.as_ref().map(|a| a.list_labels()) {
        Ok(Ok(labels)) => Some(labels),
        Ok(Err(code)) => {
            log(app, LogLevel::Warn, "plan labels not read", crate::log_fields! { "code" => code });
            None
        }
        Err(e) => {
            log(
                app,
                LogLevel::Warn,
                "plan labels not read",
                crate::log_fields! { "code" => &e.code },
            );
            None
        }
    };
    let offered = adapter.as_ref().ok().and_then(|a| a.list_issue_types().ok());
    let types = offered.unwrap_or_else(|| {
        let mut used: Vec<String> = Vec::new();
        for (issue, _) in plan_issues(&read, &built) {
            if let Some(t) = &issue.issue_type {
                if !used.contains(t) {
                    used.push(t.clone());
                }
            }
        }
        used
    });
    let catalog = PlanCatalog {
        milestones: read
            .milestones
            .iter()
            .map(|m| CatalogMilestone {
                number: m.number,
                title: m.title.clone(),
                state: m.state.clone(),
            })
            .collect(),
        types,
        statuses: read
            .project
            .status_field
            .as_ref()
            .map(|f| f.options.iter().map(|o| o.name.clone()).collect())
            .unwrap_or_default(),
        labels,
    };
    log(
        app,
        LogLevel::Debug,
        "plan catalog read",
        crate::log_fields! {
            "milestones" => catalog.milestones.len(),
            "types" => catalog.types.len(),
            "statuses" => catalog.statuses.len(),
            "labels_read" => catalog.labels.is_some(),
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    Ok(catalog)
}
