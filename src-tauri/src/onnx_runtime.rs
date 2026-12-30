//! The one ONNX Runtime environment of the process.
//!
//! `ort` allows one environment per process, for the life of the process, and it
//! refuses a second one. The embedding models and the voice detector
//! (`VOP-voice-ai-providers.md` VOP-FR-SMSX) both need it, so both take it from
//! here. A session that built its own would stop the other for the whole run.

use std::sync::Mutex;

use ort::environment::Environment;
use ort::session::builder::{AutoDevicePolicy, SessionBuilder};
use ort::session::Session;

/// EMB-FR-ICYM, VOP-FR-SMSX: the device every session runs on. A session that
/// names no policy gets CoreML on macOS, because that is the default of `ort`.
/// CoreML allocates its buffers again for each new input shape, and a large
/// embedding model then fills the memory of the machine.
pub(crate) const DEVICE_POLICY: AutoDevicePolicy = AutoDevicePolicy::PreferCPU;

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

/// A session builder on the shared environment, with [`DEVICE_POLICY`].
pub(crate) fn session_builder() -> Result<SessionBuilder, String> {
    Session::builder(&shared_environment()?)
        .map_err(|e| e.to_string())?
        .with_auto_device(DEVICE_POLICY)
        .map_err(|e| e.to_string())
}

#[cfg(feature = "desktop")]
fn builder() -> Result<ort::environment::EnvironmentBuilder, String> {
    Ok(ort::init())
}

/// RNB-FR-ONNX: the library is a file beside the program. `ort::init` would end
/// the process where it is not there.
#[cfg(not(feature = "desktop"))]
fn builder() -> Result<ort::environment::EnvironmentBuilder, String> {
    let name = if cfg!(target_os = "macos") { "libonnxruntime.dylib" } else { "libonnxruntime.so" };
    let beside = std::env::current_exe()
        .ok()
        .and_then(|program| program.parent().map(|folder| folder.join(name)))
        .filter(|path| crate::fs::probe_is_file(path))
        .ok_or("this host has no ONNX Runtime")?;
    ort::init_from(beside).map_err(|_| "the ONNX Runtime of this host cannot be used".to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::{session_builder, shared_environment};

    // VOP-FR-SMSX: a second caller gets the same environment, not a refusal.
    #[test]
    fn a_second_caller_gets_the_environment_and_no_refusal() {
        assert!(shared_environment().is_ok());
        assert!(shared_environment().is_ok());
    }

    // EMB-FR-ICYM, VOP-FR-SMSX: ONNX Runtime puts every node on the CPU. On
    // macOS, a session with no policy puts them on CoreML. Linux has no CoreML,
    // so there this test passes with any policy.
    #[test]
    fn a_session_runs_on_the_cpu() {
        static MODEL: &[u8] = include_bytes!("../../resources/models/silero_vad_16k_op15.onnx");
        let placed = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = placed.clone();
        let logger: ort::logging::LoggerFunction = Arc::new(move |_, _, _, _, message: &str| {
            if message.contains("placed on") {
                seen.lock().unwrap().push(message.to_string());
            }
        });
        session_builder()
            .unwrap()
            .with_logger(logger)
            .unwrap()
            .with_log_level(ort::logging::LogLevel::Verbose)
            .unwrap()
            .commit_from_memory(MODEL)
            .unwrap();
        let placed = placed.lock().unwrap();
        assert!(!placed.is_empty(), "no placement was reported");
        for message in placed.iter() {
            assert!(message.contains("[CPUExecutionProvider]"), "{message}");
        }
    }
}
