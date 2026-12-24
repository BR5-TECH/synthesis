//! The agents of a build under test: a script answers each turn in place of an
//! adapter (GXD-FR-QLFA).

use std::collections::BTreeMap;

use tauri::test::MockRuntime;

use super::seams::GraduationDispatch;
use crate::implementation_agents::{
    resolver, AgentIdentity, AgentRole, AgentTurn, ImplementationAgent, StartStep, SteeringWay,
    ToolCheck, ToolCheckFuture, TurnFailure, TurnFuture,
};

type AppHandle = tauri::AppHandle<MockRuntime>;

/// What a test answers for each turn and each tool check of a run.
pub trait TurnScript: Send + Sync {
    fn dispatch_graduation_turn<'a>(
        &'a self,
        app: &'a AppHandle,
        project_key: &'a str,
        turn: AgentTurn,
    ) -> TurnFuture<'a>;

    fn probe_graduation_image<'a>(
        &'a self,
        app: &'a AppHandle,
        project_key: &'a str,
        check: ToolCheck,
    ) -> ToolCheckFuture<'a>;

    fn verdict_recorded(&self) {}
}

impl<T: TurnScript> GraduationDispatch<MockRuntime> for T {
    fn agent_for<'a>(
        &'a self,
        app: &'a AppHandle,
        project_key: &'a str,
        role: AgentRole,
        overrides: Option<&BTreeMap<String, String>>,
    ) -> Result<Box<dyn ImplementationAgent + 'a>, TurnFailure> {
        // The run records the agent that the project resolves, and a project
        // that resolves none is one whose script stands for Claude Code.
        let (identity, steering) = resolver::agent_for(app, project_key, role, overrides)
            .map(|agent| (agent.identity(), agent.steering()))
            .unwrap_or_else(|_| {
                (AgentIdentity::Cli { vendor: "claude_code".to_string() }, SteeringWay::OnRead)
            });
        Ok(Box::new(ScriptedAgent { script: self, app, project_key, identity, steering }))
    }

    fn review_verdict_recorded(&self) {
        self.verdict_recorded();
    }
}

struct ScriptedAgent<'a, T> {
    script: &'a T,
    app: &'a AppHandle,
    project_key: &'a str,
    identity: AgentIdentity,
    steering: SteeringWay,
}

impl<T: TurnScript> ImplementationAgent for ScriptedAgent<'_, T> {
    fn identity(&self) -> AgentIdentity {
        self.identity.clone()
    }

    fn steering(&self) -> SteeringWay {
        self.steering
    }

    fn check_start(&self, _role: AgentRole, _step: StartStep) -> Result<(), String> {
        Ok(())
    }

    fn run_turn(&self, turn: AgentTurn) -> TurnFuture<'_> {
        self.script.dispatch_graduation_turn(self.app, self.project_key, turn)
    }

    fn check_tool(&self, check: ToolCheck) -> ToolCheckFuture<'_> {
        self.script.probe_graduation_image(self.app, self.project_key, check)
    }
}
