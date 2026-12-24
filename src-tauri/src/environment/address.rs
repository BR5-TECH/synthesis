//! The address of a remote project on a laptop (RNC-FR-ADDR).
//!
//! `remote://<environment id>/<path on the host>` stands where a local project
//! has its path. So the frontend needs no second kind of project id, and the
//! same path on two hosts gives two ids.

use serde_json::Value;

const SCHEME: &str = "remote://";

/// The address of a path in an environment. The path starts with `/`.
pub fn address_of(environment: &str, path: &str) -> String {
    format!("{SCHEME}{environment}{path}")
}

/// The environment and the path on the host.
pub fn parse(address: &str) -> Option<(&str, &str)> {
    let rest = address.strip_prefix(SCHEME)?;
    let at = rest.find('/')?;
    let (environment, path) = rest.split_at(at);
    (!environment.is_empty()).then_some((environment, path))
}

/// Replace each address of the environment in the arguments of a command with
/// the path on the host.
pub fn to_host(environment: &str, value: &mut Value) {
    match value {
        Value::String(text) => {
            if let Some((own, path)) = parse(text) {
                if own == environment {
                    *text = path.to_string();
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| to_host(environment, item)),
        Value::Object(fields) => {
            fields.values_mut().for_each(|field| to_host(environment, field));
        }
        _ => {}
    }
}

/// Give one field of a payload its address, where it holds a path.
pub fn to_laptop(environment: &str, payload: &mut Value, field: &str) {
    if let Some(Value::String(path)) = payload.get_mut(field) {
        if path.starts_with('/') {
            *path = address_of(environment, path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // RNC-FR-ADDR: the service sees only the path on the host, and an address
    // of another environment is no path of this one.
    #[test]
    fn an_address_turns_into_a_path_and_back() {
        // The frontend reads the same cases (`src/state/environmentAddress.test.ts`).
        const CONTRACT: &str = include_str!("../../../src/test/contracts/environmentAddress.json");
        let cases: Vec<Value> = serde_json::from_str(CONTRACT).unwrap();
        for case in &cases {
            let parsed = case["environment"].as_str().zip(case["path"].as_str());
            let address = case["address"].as_str().unwrap();
            assert_eq!(parse(address), parsed, "{address}");
        }
        let mut args = json!({
            "projectId": "remote://ab12/work/a",
            "paths": ["remote://ab12/work/a/x.md", "remote://cd34/work/a", 3],
            "text": "see remote://ab12/work/a",
        });
        to_host("ab12", &mut args);
        assert_eq!(
            args,
            json!({
                "projectId": "/work/a",
                "paths": ["/work/a/x.md", "remote://cd34/work/a", 3],
                "text": "see remote://ab12/work/a",
            })
        );
        let mut event = json!({ "projectId": "/work/a", "path": "x.md" });
        to_laptop("ab12", &mut event, "projectId");
        to_laptop("ab12", &mut event, "path");
        assert_eq!(event, json!({ "projectId": "remote://ab12/work/a", "path": "x.md" }));
    }
}
