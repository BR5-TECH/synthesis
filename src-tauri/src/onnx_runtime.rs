//! The one ONNX Runtime environment of the process.
//!
//! `ort` allows one environment per process, for the life of the process, and it
//! refuses a second one. The embedding models and the voice detector
//! (`VOP-voice-ai-providers.md` VOP-FR-SMSX) both need it, so both take it from
//! here. A session that built its own would stop the other for the whole run.

use std::sync::Mutex;

use ort::environment::Environment;

static ENVIRONMENT: Mutex<Option<Environment>> = Mutex::new(None);

pub(crate) fn shared_environment() -> Result<Environment, String> {
    let mut held = ENVIRONMENT.lock().map_err(|e| format!("onnx environment poisoned: {e}"))?;
    if let Some(environment) = held.as_ref() {
        return Ok(environment.clone());
    }
    let environment = builder()?.build().map_err(|e| e.to_string())?;
    *held = Some(environment.clone());
    Ok(environment)
}

#[cfg(feature = "desktop")]
fn builder() -> Result<ort::environment::EnvironmentBuilder, String> {
    Ok(ort::init())
}

/// RNB-FR-ONNX: the library is a file beside the program. `ort::init` would end
/// the process where it is not there.
#[cfg(not(feature = "desktop"))]
fn builder() -> Result<ort::environment::EnvironmentBuilder, String> {
    let name =
        if cfg!(target_os = "macos") { "libonnxruntime.dylib" } else { "libonnxruntime.so" };
    let beside = std::env::current_exe()
        .ok()
        .and_then(|program| program.parent().map(|folder| folder.join(name)))
        .filter(|path| crate::fs::probe_is_file(path))
        .ok_or("this host has no ONNX Runtime")?;
    ort::init_from(beside).map_err(|_| "the ONNX Runtime of this host cannot be used".to_string())
}

#[cfg(test)]
mod tests {
    use super::shared_environment;

    // VOP-FR-SMSX: a second caller gets the same environment, not a refusal.
    #[test]
    fn a_second_caller_gets_the_environment_and_no_refusal() {
        assert!(shared_environment().is_ok());
        assert!(shared_environment().is_ok());
    }
}
