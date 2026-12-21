//! The volume operations of both Docker backends (EAC-FR-HYHG, EAC-FR-WVBY).
//!
//! Split out of `runtime.rs` for size alone.

use super::RuntimeError;

/// EAC-FR-HYHG: the label that names the execution directory of a volume.
pub const CHECKOUT_LABEL: &str = "synthesis.build-folder.checkout";

/// EAC-FR-HYHG: one volume, and the execution directory it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildVolume {
    pub name: String,
    pub checkout: String,
}

/// The arguments that list the volumes of build folders: one line for each,
/// the name, a tab, and the execution directory.
pub(super) fn list_args() -> [String; 6] {
    [
        "volume".to_string(),
        "ls".to_string(),
        "--filter".to_string(),
        format!("label={CHECKOUT_LABEL}"),
        "--format".to_string(),
        format!("{{{{.Name}}}}\t{{{{.Label \"{CHECKOUT_LABEL}\"}}}}"),
    ]
}

/// Reads the answer of [`list_args`]. A line of another shape is left out.
pub(super) fn parse_list(stdout: &[u8]) -> Vec<BuildVolume> {
    String::from_utf8_lossy(stdout)
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(name, checkout)| BuildVolume {
            name: name.to_string(),
            checkout: checkout.to_string(),
        })
        .collect()
}

/// The arguments that create `volume`.
pub(super) fn create_args(volume: &BuildVolume) -> [String; 5] {
    [
        "volume".to_string(),
        "create".to_string(),
        "--label".to_string(),
        format!("{CHECKOUT_LABEL}={}", volume.checkout),
        volume.name.clone(),
    ]
}

/// What a volume command of the CLI answered.
pub(super) fn answered(output: &std::process::Output) -> Result<(), RuntimeError> {
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(RuntimeError::LaunchFailed(said.trim().chars().take(200).collect()))
}

/// The volumes of one Engine answer.
#[cfg_attr(test, allow(dead_code))]
pub(super) fn of_engine(volumes: Vec<bollard::models::Volume>) -> Vec<BuildVolume> {
    volumes
        .into_iter()
        .filter_map(|volume| {
            let checkout = volume.labels.get(CHECKOUT_LABEL)?.clone();
            Some(BuildVolume { name: volume.name, checkout })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAC-FR-HYHG: the CLI vectors name the label, and the list is read back.
    #[test]
    fn the_cli_vectors_carry_the_label() {
        let args = list_args();
        assert_eq!(args[3], "label=synthesis.build-folder.checkout");
        assert_eq!(args[5], "{{.Name}}\t{{.Label \"synthesis.build-folder.checkout\"}}");
        let volume = BuildVolume { name: "synthesis-build-1".into(), checkout: "/w/a b".into() };
        assert_eq!(
            create_args(&volume),
            [
                "volume",
                "create",
                "--label",
                "synthesis.build-folder.checkout=/w/a b",
                "synthesis-build-1"
            ]
        );
        assert_eq!(parse_list(b"synthesis-build-1\t/w/a b\nnoise\n"), [volume]);
        assert!(parse_list(b"").is_empty());
    }

    // EAC-FR-HYHG: the Engine answer gives the same volumes, and one with no
    // label is left out.
    #[test]
    fn the_engine_answer_gives_the_labelled_volumes() {
        let labelled = bollard::models::Volume {
            name: "synthesis-build-1".into(),
            labels: [(CHECKOUT_LABEL.to_string(), "/w/a".to_string())].into(),
            ..Default::default()
        };
        let other = bollard::models::Volume { name: "pg".into(), ..Default::default() };
        assert_eq!(
            of_engine(vec![labelled, other]),
            [BuildVolume { name: "synthesis-build-1".into(), checkout: "/w/a".into() }]
        );
    }
}
