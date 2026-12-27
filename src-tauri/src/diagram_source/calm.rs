//! The checks of a read of a CALM document (`CLM-calm-model.md` CLM-FR-IOJT):
//! the schema, the references, and the loop check. The frontend runs the same
//! checks (`src/calm/engine.ts`, `src/calm/references.ts`, `src/calm/graph.ts`),
//! and `src/calm/checks.cases.json` tests both sides.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde_json::Value;

/// CLM-FR-KDTA: the meta schema files of `@finos/calm-schema` 1.3.0, as the
/// package holds them.
const SCHEMAS: [&str; 11] = [
    include_str!("../../../resources/calm/calm.json"),
    include_str!("../../../resources/calm/calm-timeline.json"),
    include_str!("../../../resources/calm/control-requirement.json"),
    include_str!("../../../resources/calm/control.json"),
    include_str!("../../../resources/calm/core.json"),
    include_str!("../../../resources/calm/decorators.json"),
    include_str!("../../../resources/calm/evidence.json"),
    include_str!("../../../resources/calm/flow.json"),
    include_str!("../../../resources/calm/interface.json"),
    include_str!("../../../resources/calm/timeline.json"),
    include_str!("../../../resources/calm/units.json"),
];

/// CLM-FR-OIGM: the most problems that a schema error lists.
const SHOWN_PROBLEMS: usize = 5;

/// CLM-FR-ODQZ: the step that a document fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalmStep {
    Schema,
    References,
    Graph,
}

/// A document that fails a step: the error statement and the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalmFault {
    pub step: CalmStep,
    pub statement: &'static str,
    pub reason: String,
}

/// CLM-FR-BWGJ: the validator of CALM 1.3, compiled once. It gets each schema
/// file from the build and nothing from the network.
static VALIDATOR: LazyLock<jsonschema::Validator> = LazyLock::new(|| {
    let schemas: Vec<Value> = SCHEMAS
        .iter()
        .map(|text| serde_json::from_str(text).expect("a CALM schema file"))
        .collect();
    let resources = schemas
        .iter()
        .map(|schema| (schema["$id"].as_str().expect("the id of a CALM schema"), schema.clone()));
    let registry =
        jsonschema::Registry::new().extend(resources).and_then(|r| r.prepare()).expect("schemas");
    jsonschema::options()
        .with_draft(jsonschema::Draft::Draft202012)
        .with_registry(&registry)
        // The frontend checks the digits of a date and the form of nothing else.
        // The other formats are those of the JSON Schema that CALM builds on.
        .should_validate_formats(true)
        .with_format("date", is_date)
        .with_format("uri", |_: &str| true)
        .with_format("uri-reference", |_: &str| true)
        .with_format("regex", |_: &str| true)
        .build(&schemas[0])
        .expect("the CALM schema compiles")
});

/// Four digits, two, and two, as `src/calm/engine.ts` reads a date.
fn is_date(text: &str) -> bool {
    text.len() == 10
        && text.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// CLM-FR-IOJT: `Ok` for a document that a read of the frontend draws.
pub fn check_document(document: &Value) -> Result<(), CalmFault> {
    check_schema(document)?;
    check_references(document)?;
    check_loops(document)
}

/// CLM-FR-BWGJ, CLM-FR-OIGM.
fn check_schema(document: &Value) -> Result<(), CalmFault> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut lines: Vec<String> = Vec::new();
    for error in VALIDATOR.iter_errors(document) {
        for line in problem_lines(&error) {
            if seen.insert(line.clone()) && lines.len() < SHOWN_PROBLEMS {
                lines.push(line);
            }
        }
    }
    if lines.is_empty() {
        return Ok(());
    }
    let more = seen.len() - lines.len();
    if more > 0 {
        lines
            .push(format!("… and {more} more {}.", if more == 1 { "problem" } else { "problems" }));
    }
    Err(CalmFault {
        step: CalmStep::Schema,
        statement: "The CALM source does not match the CALM 1.3 schema.",
        reason: lines.join("\n"),
    })
}

/// The lines of one error. The error of a combining keyword prints the whole
/// value and no cause, so the errors of its parts stand in for it.
fn problem_lines(error: &jsonschema::ValidationError<'_>) -> Vec<String> {
    use jsonschema::error::ValidationErrorKind::{AnyOf, OneOfNotValid};
    if let AnyOf { context } | OneOfNotValid { context } = error.kind() {
        let parts: Vec<String> = context.iter().flatten().flat_map(problem_lines).collect();
        if !parts.is_empty() {
            return parts;
        }
    }
    let at = error.instance_path().to_string();
    vec![format!("{}: {}", if at.is_empty() { "/" } else { &at }, error.masked())]
}

/// The objects of the array at `key`.
fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// The type of a relationship and its body.
fn relationship_type(relationship: &Value) -> Option<(&str, &Value)> {
    let types = relationship.get("relationship-type")?.as_object()?;
    types.iter().next().map(|(kind, body)| (kind.as_str(), body))
}

/// The items that a document names and does not hold.
struct Missing<'a> {
    nodes: HashSet<&'a str>,
    relationships: HashSet<&'a str>,
    lines: Vec<String>,
}

impl Missing<'_> {
    fn add(&mut self, id: &str, at: String) {
        self.lines.push(format!("\"{id}\" does not exist (named at {at})."));
    }

    fn need_node(&mut self, id: Option<&str>, at: String) {
        if let Some(id) = id.filter(|id| !self.nodes.contains(id)) {
            self.add(id, at);
        }
    }

    fn need_nodes(&mut self, body: &Value, at: &str) {
        for (n, id) in list(body, "nodes").iter().enumerate() {
            self.need_node(id.as_str(), format!("{at}/nodes/{n}"));
        }
    }

    fn need_relationship(&mut self, id: Option<&str>, at: String) {
        if let Some(id) = id.filter(|id| !self.relationships.contains(id)) {
            self.add(id, at);
        }
    }
}

/// CLM-FR-DFFG, CLM-FR-DHXO.
fn check_references(document: &Value) -> Result<(), CalmFault> {
    let (nodes, relationships, flows) =
        (list(document, "nodes"), list(document, "relationships"), list(document, "flows"));
    let ids = |items: &'_ [Value]| -> Vec<String> {
        items.iter().filter_map(|item| text(item, "unique-id")).map(str::to_string).collect()
    };
    let mut twice: Vec<String> = Vec::new();
    for items in [nodes, relationships, flows] {
        let mut seen = HashSet::new();
        for id in ids(items) {
            if !seen.insert(id.clone()) && !twice.contains(&id) {
                twice.push(id);
            }
        }
    }
    if !twice.is_empty() {
        let lines: Vec<String> =
            twice.iter().map(|id| format!("\"{id}\" is used more than once.")).collect();
        return Err(CalmFault {
            step: CalmStep::References,
            statement: "The architecture uses one unique-id more than once.",
            reason: lines.join("\n"),
        });
    }

    let interfaces: HashMap<&str, HashSet<&str>> = nodes
        .iter()
        .filter_map(|node| {
            let own = list(node, "interfaces").iter().filter_map(|i| text(i, "unique-id"));
            Some((text(node, "unique-id")?, own.collect()))
        })
        .collect();
    let mut missing = Missing {
        // An empty id names nothing.
        nodes: interfaces.keys().copied().filter(|id| !id.is_empty()).collect(),
        relationships: relationships
            .iter()
            .filter_map(|r| text(r, "unique-id"))
            .filter(|id| !id.is_empty())
            .collect(),
        lines: Vec::new(),
    };
    for (r, relationship) in relationships.iter().enumerate() {
        let Some((kind, body)) = relationship_type(relationship) else { continue };
        let at = format!("/relationships/{r}/relationship-type/{kind}");
        match kind {
            "interacts" => {
                missing.need_node(text(body, "actor"), format!("{at}/actor"));
                missing.need_nodes(body, &at);
            }
            "connects" => {
                for end in ["source", "destination"] {
                    let Some(side) = body.get(end) else { continue };
                    let node = text(side, "node");
                    missing.need_node(node, format!("{at}/{end}/node"));
                    // A node that does not exist has no interfaces to compare with.
                    let Some(known) = node.and_then(|node| interfaces.get(node)) else { continue };
                    for (i, id) in list(side, "interfaces").iter().enumerate() {
                        if let Some(id) = id.as_str().filter(|id| !known.contains(id)) {
                            missing.add(id, format!("{at}/{end}/interfaces/{i}"));
                        }
                    }
                }
            }
            "deployed-in" | "composed-of" => {
                missing.need_node(text(body, "container"), format!("{at}/container"));
                missing.need_nodes(body, &at);
            }
            "options" => {
                for (d, decision) in body.as_array().into_iter().flatten().enumerate() {
                    missing.need_nodes(decision, &format!("{at}/{d}"));
                    for (n, id) in list(decision, "relationships").iter().enumerate() {
                        missing
                            .need_relationship(id.as_str(), format!("{at}/{d}/relationships/{n}"));
                    }
                }
            }
            _ => {}
        }
    }
    for (f, flow) in flows.iter().enumerate() {
        for (t, transition) in list(flow, "transitions").iter().enumerate() {
            missing.need_relationship(
                text(transition, "relationship-unique-id"),
                format!("/flows/{f}/transitions/{t}/relationship-unique-id"),
            );
        }
    }
    if missing.lines.is_empty() {
        return Ok(());
    }
    Err(CalmFault {
        step: CalmStep::References,
        statement: "The architecture refers to an item that does not exist.",
        reason: missing.lines.join("\n"),
    })
}

/// CLM-FR-EKSX: a group that holds itself, directly or through other groups.
fn check_loops(document: &Value) -> Result<(), CalmFault> {
    // The containers in document order, each with its members.
    let mut order: Vec<&str> = Vec::new();
    let mut members: HashMap<&str, Vec<&str>> = HashMap::new();
    for relationship in list(document, "relationships") {
        let Some(("deployed-in" | "composed-of", body)) = relationship_type(relationship) else {
            continue;
        };
        let Some(container) = text(body, "container") else { continue };
        order.push(container);
        let held = list(body, "nodes").iter().filter_map(Value::as_str);
        members.entry(container).or_default().extend(held);
    }
    let mut done: HashSet<&str> = HashSet::new();
    for start in order {
        // The groups from `start` to here, each with its next member. A list and
        // no recursion, because the document is untrusted and can nest deeply.
        let mut path: Vec<(&str, usize)> = vec![(start, 0)];
        let mut open: HashSet<&str> = HashSet::from([start]);
        while let Some((id, next)) = path.last_mut() {
            let id = *id;
            let member =
                if done.contains(id) { None } else { members.get(id).and_then(|m| m.get(*next)) };
            *next += 1;
            let Some(member) = member.copied() else {
                done.insert(id);
                open.remove(id);
                path.pop();
                continue;
            };
            if !open.insert(member) {
                let ids = path.iter().map(|(id, _)| *id).skip_while(|id| *id != member);
                return Err(CalmFault {
                    step: CalmStep::Graph,
                    statement: "The architecture holds a containment loop.",
                    reason: loop_words(document, ids.chain([member])),
                });
            }
            path.push((member, 0));
        }
    }
    Ok(())
}

/// The names of the nodes of a loop: `"A" holds "B" holds "A"`.
fn loop_words<'a>(document: &Value, ids: impl Iterator<Item = &'a str>) -> String {
    let name = |id: &str| {
        let node = list(document, "nodes").iter().find(|n| text(n, "unique-id") == Some(id));
        format!("\"{}\"", node.and_then(|n| text(n, "name")).unwrap_or(id))
    };
    ids.map(name).collect::<Vec<_>>().join(" holds ")
}

#[cfg(test)]
mod tests {
    use super::*;

    // CLM-FR-IOJT, CLM-FR-DFFG, CLM-FR-DHXO, CLM-FR-EKSX, CLM-FR-BWGJ: the
    // cases that `src/calm/checks.test.ts` runs too.
    #[test]
    fn the_shared_cases_end_at_the_same_step() {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../../../src/calm/checks.cases.json")).unwrap();
        assert!(cases.len() > 10);
        for case in &cases {
            let name = case["name"].as_str().unwrap();
            let fault = check_document(&case["document"]).err();
            let step = fault.as_ref().map(|f| match f.step {
                CalmStep::Schema => "schema",
                CalmStep::References => "references",
                CalmStep::Graph => "graph",
            });
            assert_eq!(step, case["step"].as_str(), "{name}: {fault:?}");
            if let Some(statement) = text(case, "statement") {
                assert_eq!(fault.as_ref().unwrap().statement, statement, "{name}");
            }
            for part in list(case, "reason") {
                let reason = &fault.as_ref().unwrap().reason;
                assert!(reason.contains(part.as_str().unwrap()), "{name}: {reason}");
            }
        }
    }

    // CLM-FR-OIGM: a hostile document ends the check with a short reason.
    #[test]
    fn a_document_with_many_faults_gives_a_short_reason() {
        let nodes = vec![serde_json::json!({}); 20_000];
        let fault = check_document(&serde_json::json!({ "nodes": nodes })).unwrap_err();
        assert_eq!(fault.reason.lines().count(), SHOWN_PROBLEMS + 1);
        assert!(fault.reason.ends_with(" more problems."), "{}", fault.reason);
    }

    // CLM-FR-EKSX: a long chain of groups ends the check and not the thread.
    #[test]
    fn a_deep_chain_of_groups_is_checked() {
        let held = |i: usize| {
            serde_json::json!({ "relationship-type": { "composed-of": {
                "container": format!("n{i}"), "nodes": [format!("n{}", i + 1)] } } })
        };
        let chain: Vec<Value> = (0..20_000).map(held).collect();
        assert_eq!(
            check_loops(&serde_json::json!({ "nodes": [], "relationships": chain })),
            Ok(())
        );
    }
}
