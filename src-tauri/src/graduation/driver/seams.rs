//! The seams the loop is driven through (GRL-FR-UVJP, GXD-FR-DRFF).

use std::collections::BTreeMap;

use crate::implementation_agents::{resolver, AgentRole, ImplementationAgent, TurnFailure};

/// GXD-FR-DRFF: the single seam through which a graduation reaches an
/// implementation agent, in the substitution sense as well as the routing one.
///
/// The loop asks for the agent of a role and never constructs one.
/// [`ProjectAgents`] is what production binds, at the one place a run is handed
/// to the loop; a build under test binds agents of its own, which return any
/// report or failure of the port with no integration resolved, no credential
/// readable, and no container runtime present. No command, project setting, or
/// provider record selects between them, so a substitution is a test's act
/// rather than a configuration.
///
/// Generic over the Tauri runtime rather than over the whole loop: `R` is a
/// parameter of the *trait*, so `dyn GraduationDispatch<R>` is still a trait
/// object for whichever concrete runtime the caller has.
pub trait GraduationDispatch<R: tauri::Runtime>: Send + Sync {
    /// IMA-FR-XOPN: the agent that `role` is bound to now. `overrides` are the
    /// stage overrides of the Factory item the run belongs to (FOR-FR-TFKN).
    fn agent_for<'a>(
        &'a self,
        app: &'a tauri::AppHandle<R>,
        project_key: &'a str,
        role: AgentRole,
        overrides: Option<&BTreeMap<String, String>>,
    ) -> Result<Box<dyn ImplementationAgent + 'a>, TurnFailure>;

    /// GXD-FR-TBOW: the `review verdict` record of a review is durable, and the
    /// verdict has had no effect yet. The loop calls this on its own thread and
    /// waits for it.
    ///
    /// Production does nothing here. A scripted implementation uses it to land
    /// an act between the verdict and the apply, a moment no turn can reach
    /// (GTE-FR-KVYE).
    fn review_verdict_recorded(&self) {}
}

/// The production seam: the agents that the author bound the project to.
pub struct ProjectAgents;

impl<R: tauri::Runtime> GraduationDispatch<R> for ProjectAgents {
    fn agent_for<'a>(
        &'a self,
        app: &'a tauri::AppHandle<R>,
        project_key: &'a str,
        role: AgentRole,
        overrides: Option<&BTreeMap<String, String>>,
    ) -> Result<Box<dyn ImplementationAgent + 'a>, TurnFailure> {
        resolver::agent_for(app, project_key, role, overrides)
    }
}
