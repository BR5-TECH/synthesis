//! The scripted seam every test in this module runs against (CVL-FR-11).
//!
//! A build under test substitutes a whole completion model rather than
//! intercepting a URL, so no request leaves the machine and no token is
//! spent. Nothing here is compiled into a shipped build.

use super::*;

// ---------------------------------------------------------------------------
// The scripted seam (CVL-FR-11)
// ---------------------------------------------------------------------------

/// The host a scripted `tls_untrusted` failure names.
pub const SCRIPTED_TLS_HOST: &str = "provider.test";

/// A [`CompletionSeam`] backed by `rig`'s own `MockCompletionModel`.
///
/// Compiled into test builds only. It drives the scripted model through
/// [`build_completion_request`] and `run_model` — the same assembly and the same
/// driver the production clients use — so what it exercises is the real path
/// with the network removed, rather than a parallel one that happens to agree.
/// One scripted reply: prose, tool calls, or both (CVL-FR-12).
///
/// `text` alone ends a turn; naming tools makes this reply a round in the middle
/// of one. A script of these is how every path through the loop — a refusal fed
/// back, the bound reached, a final reply with no prose — is driven without a
/// request leaving the machine.
#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub struct ScriptedReply {
    pub text: String,
    /// The tools to ask for, as `(name, arguments)`.
    pub tools: Vec<(String, serde_json::Value)>,
    /// CVL-FR-31: what the provider ran for itself while carrying this call —
    /// the traffic a real OpenRouter reply reports in its reasoning blocks. A
    /// script names these to drive a search, a fetch, several of either, and a
    /// provider that reports its own tool failing, without a request leaving the
    /// machine.
    pub native: Vec<ScriptedNativeCall>,
    /// CVL-FR-28: the input-token split this reply's provider reports, or `None`
    /// for one that reports nothing — which is what `rig`'s mock model yields on
    /// its own and so what an unadorned script gets.
    pub usage: Option<InputTokens>,
    /// CVL-FR-34: the provider's own count of the tool loop it ran while
    /// carrying this call, for the records that name it. `None` stands for a
    /// provider that counts nothing.
    pub native_usage: Option<NativeToolUsage>,
    /// CVL-FR-40: the upstream a routing provider reports this call was served
    /// by, for the records that name it. `None` stands for a provider that
    /// names none, which is every provider reached directly.
    pub served_by: Option<String>,
    /// CVL-FR-28: what this call presented, as a provider that counts it says.
    pub prompt_tokens: Option<u64>,
    /// CVL-FR-EKHH: where set, each tool call gets the id of this prefix and
    /// its position, as a Responses provider gives one as its `call_id`.
    /// `None` gives each call the id `call-{position}`.
    pub call_id_prefix: Option<String>,
    /// CVL-FR-XBMT: the model id the response reports. `None` stands for a
    /// response that names no model, which is what `rig`'s mock yields.
    pub response_model: Option<String>,
    /// CVL-FR-ETAH: the thinking that stands before the text and the calls of a
    /// reply that asks for tools.
    pub thinking: Option<String>,
}

/// CVL-FR-31: one tool a scripted provider ran for itself.
///
/// `id` is the provider's own identifier where a script names one, and `None`
/// where it does not — which is the case the loop derives an id for, exactly as
/// a real reply carrying a block with no `tool_call_id` is.
#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub struct ScriptedNativeCall {
    pub name: String,
    pub arguments: String,
    pub result: String,
    pub id: Option<String>,
}

/// `text` as a comment holds it, with its spoken part (CVL-FR-AGNN). A blank
/// text stays blank, so a script can still answer with nothing.
#[cfg(test)]
pub fn said(text: impl Into<String>) -> String {
    let text = text.into();
    if text.trim().is_empty() {
        return text;
    }
    format!("{text}\n\n<spoken>Short.</spoken>")
}

#[cfg(test)]
impl ScriptedReply {
    /// A reply that answers and asks for nothing.
    pub fn answer(text: impl Into<String>) -> Self {
        Self::unspoken(said(text))
    }

    /// A reply that holds `text` as it stands, with no spoken part added.
    pub fn unspoken(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tools: Vec::new(),
            native: Vec::new(),
            usage: None,
            native_usage: None,
            served_by: None,
            prompt_tokens: None,
            call_id_prefix: None,
            response_model: None,
            thinking: None,
        }
    }

    /// A reply that asks for one tool and says nothing.
    pub fn calls(name: &str, arguments: serde_json::Value) -> Self {
        Self {
            text: String::new(),
            tools: vec![(name.to_string(), arguments)],
            native: Vec::new(),
            usage: None,
            native_usage: None,
            served_by: None,
            prompt_tokens: None,
            call_id_prefix: None,
            response_model: None,
            thinking: None,
        }
    }

    /// CVL-FR-31: a reply reporting one tool the provider ran for itself, and
    /// the result it produced. Such a reply carries no prose, which is the
    /// shape of a provider that searched and then said nothing — an empty reply
    /// (CVL-FR-13), the provider having given the model the result inside this
    /// same call. The ordinary shape is prose *and* this report together, which
    /// [`ScriptedReply::answer`] and `and_native` compose.
    pub fn native(name: &str, arguments: &str, result: &str) -> Self {
        Self::default().and_native(name, arguments, result)
    }

    /// Report a further provider-run tool in the same reply (CVL-FR-31).
    pub fn and_native(self, name: &str, arguments: &str, result: &str) -> Self {
        self.and_native_call(ScriptedNativeCall {
            name: name.to_string(),
            arguments: arguments.to_string(),
            result: result.to_string(),
            id: None,
        })
    }

    /// The same, for a provider that names the call's id itself — which is what
    /// OpenRouter does, and what a result is matched to its call by.
    pub fn and_native_with_id(self, id: &str, name: &str, arguments: &str, result: &str) -> Self {
        self.and_native_call(ScriptedNativeCall {
            name: name.to_string(),
            arguments: arguments.to_string(),
            result: result.to_string(),
            id: Some(id.to_string()),
        })
    }

    fn and_native_call(mut self, call: ScriptedNativeCall) -> Self {
        self.native.push(call);
        self
    }

    /// CVL-FR-28: a reply whose provider reports its input-token split, for the
    /// records that name what caching came to.
    pub fn reporting(mut self, cached: u64, uncached: u64) -> Self {
        self.usage = Some(InputTokens { cached, uncached });
        self
    }

    /// CVL-FR-40 / CVL-FR-28: a reply whose provider reports which upstream
    /// carried it and what it presented, for the records that name them.
    pub fn routed_by(mut self, upstream: &str, prompt_tokens: u64) -> Self {
        self.served_by = Some(upstream.to_string());
        self.prompt_tokens = Some(prompt_tokens);
        self
    }

    /// CVL-FR-XBMT: a reply whose response names the model that served it.
    pub fn served_model(mut self, model: &str) -> Self {
        self.response_model = Some(model.to_string());
        self
    }

    /// CVL-FR-34: a reply whose provider counts its own tool loop, for the
    /// records that name those counts.
    pub fn counting(
        mut self,
        requested: Option<u32>,
        executed: Option<u32>,
        web_searches: Option<u32>,
    ) -> Self {
        self.native_usage = NativeToolUsage::reported(requested, executed, web_searches);
        self
    }

    /// A reply that says something *and* asks for a tool — the case CVL-FR-13
    /// turns on at the bound.
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    /// CVL-FR-ETAH: a reply that thought before it asked for its tools.
    pub fn after_thinking(mut self, thinking: &str) -> Self {
        assert!(!self.tools.is_empty(), "only a reply with tools goes back with its thinking");
        self.thinking = Some(thinking.to_string());
        self
    }

    /// Ask for a further tool in the same reply (CVL-FR-12).
    pub fn and_calls(mut self, name: &str, arguments: serde_json::Value) -> Self {
        self.tools.push((name.to_string(), arguments));
        self
    }

    /// CVL-FR-EKHH: give each tool call of this reply the id the Responses
    /// route gives as its `call_id`. The call at position `n` gets the id
    /// `{prefix}{n}`.
    pub fn with_call_ids(mut self, prefix: &str) -> Self {
        self.call_id_prefix = Some(prefix.to_string());
        self
    }
}

#[cfg(test)]
pub struct ScriptedCompletion {
    pub(super) replies: Mutex<std::collections::VecDeque<Result<ScriptedReply, &'static str>>>,
    pub(super) seen: Mutex<Vec<(AgentRequest, AiApiCall)>>,
    /// Every exchange the seam was given, in call order — which is how a test
    /// sees that round two carried round one's tool result (CVL-FR-12).
    pub(super) exchanges: Mutex<Vec<Vec<rig::completion::Message>>>,
    /// How long `complete` pretends the model takes, so a cancellation or a
    /// concurrency bound has a window to be observed in.
    pub(super) delay: Duration,
    /// How many calls have ever been inside `complete` at once — the only place
    /// AGC-FR-25's bound can be measured without racing it.
    pub(super) concurrency: Mutex<(usize, usize)>,
    /// The structured provider errors that a scripted `Err(SCRIPTED_STRUCTURED)`
    /// stands for, in order (CVL-FR-35, CVL-FR-PFNV).
    pub(super) structured: Mutex<std::collections::VecDeque<CallFailure>>,
}

/// A scripted failure that takes the next structured provider error of
/// [`ScriptedCompletion::push_structured`].
#[cfg(test)]
pub const SCRIPTED_STRUCTURED: &str = "scripted_structured";

#[cfg(test)]
impl ScriptedCompletion {
    /// Queue one structured provider error for the next
    /// `Err(SCRIPTED_STRUCTURED)` of the script.
    pub fn push_structured(&self, failure: CallFailure) {
        self.structured.lock().unwrap_or_else(|e| e.into_inner()).push_back(failure);
    }

    /// Add a reply to the end of the script.
    pub fn push(&self, reply: Result<ScriptedReply, &'static str>) {
        self.replies.lock().unwrap_or_else(|e| e.into_inner()).push_back(reply);
    }

    /// The common case: a script of plain text answers, each ending its turn.
    pub fn new(replies: Vec<Result<String, &'static str>>) -> Self {
        Self::scripted(replies.into_iter().map(|reply| reply.map(ScriptedReply::answer)).collect())
    }

    /// A script that can ask for tools (CVL-FR-12).
    pub fn scripted(replies: Vec<Result<ScriptedReply, &'static str>>) -> Self {
        Self {
            replies: Mutex::new(replies.into_iter().collect()),
            seen: Mutex::new(Vec::new()),
            exchanges: Mutex::new(Vec::new()),
            delay: Duration::ZERO,
            concurrency: Mutex::new((0, 0)),
            structured: Mutex::new(std::collections::VecDeque::new()),
        }
    }

    /// Every exchange the seam was handed, in call order.
    pub fn exchanges(&self) -> Vec<Vec<rig::completion::Message>> {
        self.exchanges.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// How many times the seam was called — the loop's rounds (CVL-FR-13).
    pub fn call_count(&self) -> usize {
        self.exchanges.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// The greatest number of calls that were ever in flight at once.
    pub fn peak_concurrency(&self) -> usize {
        self.concurrency.lock().unwrap_or_else(|e| e.into_inner()).1
    }

    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn requests(&self) -> Vec<(AgentRequest, AiApiCall)> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// How many requests the seam has been given, without cloning any of them.
    ///
    /// For the poll loops, which ask only whether a call has started yet.
    /// [`requests`](Self::requests) deep-clones every `AgentRequest` it answers
    /// with — each carrying the compiled instructions, the input sections, and
    /// every tool's schema — and clones them while it holds the mutex
    /// `complete` takes on entry. A loop reading that every few milliseconds
    /// delays the call it is waiting for, which is the shape of defect
    /// `wait_for_record` was fixed for.
    pub fn requests_len(&self) -> usize {
        self.seen.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

/// So a test can hold on to the seam it injected and read back what it was
/// given, without the registry having to expose the box it owns.
#[cfg(test)]
impl<T: CompletionSeam + ?Sized> CompletionSeam for Arc<T> {
    fn complete(
        &self,
        request: &AgentRequest,
        exchange: &[rig::completion::Message],
        endpoint: &AiApiCall,
        timeout: Duration,
    ) -> Result<ModelReply, CallFailure> {
        (**self).complete(request, exchange, endpoint, timeout)
    }
}

/// The literal pieces of a template, in order, with both placeholders of
/// CVL-FR-04 taken out — the parts a compiled prompt reproduces byte-for-byte
/// however the two substituted values happen to read.
///
/// Mirrors [`substitute_once`]'s scan, a placeholder occurring twice being
/// literal text on its second appearance in both.
#[cfg(test)]
fn template_segments(template: &str) -> Vec<&str> {
    let mut segments = Vec::new();
    let mut rest = template;
    let mut pending = vec![
        AGENT_NAME_PLACEHOLDER,
        AGENT_TITLE_PLACEHOLDER,
        AGENT_INSTRUCTIONS_PLACEHOLDER,
        SPOKEN_LANGUAGE_PLACEHOLDER,
        TOPICS_PLACEHOLDER,
        MEMORY_PLACEHOLDER,
    ];
    while !pending.is_empty() {
        let Some((at, index)) = pending
            .iter()
            .enumerate()
            .filter_map(|(i, needle)| rest.find(needle).map(|at| (at, i)))
            .min()
        else {
            break;
        };
        let needle = pending.remove(index);
        segments.push(&rest[..at]);
        rest = &rest[at + needle.len()..];
    }
    segments.push(rest);
    segments
}

/// Whether `compiled` is `template` with its placeholders filled — the check the
/// scripted seam makes without knowing which agent the turn was for, so it holds
/// whatever title and instructions were substituted.
///
/// The first segment must lead and the last must trail, so nothing can be
/// prepended or appended to a compiled prompt; the middles must occur in order,
/// so the template's own body cannot be reordered or dropped.
#[cfg(test)]
pub(super) fn carries_template(compiled: &str, template: &str) -> bool {
    let segments = template_segments(template);
    let (first, rest) = segments.split_first().expect("at least one segment");
    let (last, middles) = rest.split_last().expect("at least two segments");
    if !compiled.starts_with(first) || !compiled.ends_with(last) {
        return false;
    }
    // Between the prefix and the suffix, in order. Anything not a segment is a
    // substituted value, which this check deliberately says nothing about.
    let mut cursor = &compiled[first.len()..compiled.len() - last.len()];
    for segment in middles {
        match cursor.find(segment) {
            Some(at) => cursor = &cursor[at + segment.len()..],
            None => return false,
        }
    }
    true
}

#[cfg(test)]
impl CompletionSeam for ScriptedCompletion {
    fn complete(
        &self,
        request: &AgentRequest,
        exchange: &[rig::completion::Message],
        endpoint: &AiApiCall,
        _timeout: Duration,
    ) -> Result<ModelReply, CallFailure> {
        // CVL-FR-01 / CVL-FR-02 / CVL-FR-04: asserted here rather than in one test, so
        // every dispatch this module exercises is a witness to it.
        // `AgentRequest` derives `Default` and its fields are public, so a
        // second construction site added later could reach a model with raw
        // instructions, an uncompiled template, or nothing at all; this is what
        // stops that landing green.
        //
        // The whole template must be present around whatever was substituted
        // into it — checking only that the instructions are non-empty would pass
        // against a request carrying the agent's instructions bare.
        //
        // CVL-FR-ZLSM: a compaction call carries the compaction prompt and no
        // tool of any kind. It is not a turn's own call, so the checks below on
        // the turn's prompt and tool set do not apply to it.
        let compaction_instructions =
            crate::prompts::instruction_text(super::compaction::COMPACT_PROMPT_TEMPLATE);
        // AGC-FR-QEOF: a translation call is not a turn's call either, and it
        // offers no tool on the same terms.
        let translation_instructions =
            crate::prompts::instruction_text(super::translation::TRANSLATE_PROMPT_TEMPLATE);
        // AGR-FR-CMVS: nor is the call that writes an agent card.
        let card_instructions =
            crate::prompts::instruction_text(super::agent_cards::AGENT_CARD_PROMPT_TEMPLATE);
        let is_compaction = request.instructions == compaction_instructions
            || request.instructions == translation_instructions
            || request.instructions == card_instructions
            // CVL-FR-NSSA: nor is the image check.
            || request.instructions == super::image_check_request().instructions
            // MNT-FR-YOAL: nor is the triage of an event.
            || request.instructions
                == crate::prompts::instruction_text(crate::factory::maintainer::triage::PROMPT);
        if is_compaction {
            assert!(
                request.tools.is_empty() && request.native_tools.is_empty(),
                "a compaction or translation call offers no tool",
            );
        }
        // DLG-FR-DKCH: a turn that holds the delegation tool has its rules
        // after the compiled prompt, and no other turn has them.
        let delegation_rules = format!(
            "\n\n{}",
            crate::prompts::instruction_text(super::delegate_tool::DELEGATION_PROMPT_TEMPLATE)
        );
        let delegates =
            request.tools.iter().any(|t| t.name == super::delegate_tool::DELEGATE_TOOL_NAME);
        let compiled = request.instructions.strip_suffix(&delegation_rules);
        assert_eq!(compiled.is_some(), delegates, "the delegation rules go with the tool");
        let instructions = compiled.unwrap_or(&request.instructions);
        // DLG-FR-WRDE, DLG-FR-BUIU: the turn of a sub-agent has its own prompt
        // and no tool outside the list.
        // DRM-FR-EHLG, DRM-FR-POFR: a dream has its own prompt, and no tool that acts.
        let is_dream = carries_template(instructions, super::dreaming::DREAM_PROMPT_TEMPLATE);
        if is_dream {
            let own = [crate::tools::end_dream::NAME];
            let allowed = |name: &str| {
                super::is_read_only_tool(name)
                    || own.contains(&name)
                    || crate::tools::memory_tools::WRITING.contains(&name)
            };
            assert!(request.tools.iter().all(|t| allowed(&t.name)), "a dream only reads");
        }
        let is_sub_agent =
            carries_template(instructions, super::sub_agent::SUB_AGENT_PROMPT_TEMPLATE);
        if is_sub_agent {
            assert!(
                request.tools.iter().all(|t| super::sub_agent::sub_agent_may_use(&t.name)),
                "a sub-agent is offered only its own tools",
            );
        }
        // CVL-FR-03: any of the compiled prompts satisfies this; which of them a
        // turn should have carried is the origin kind's business and is asserted
        // where the origin is known.
        let carries_a_compiled_prompt =
            SURFACES.iter().any(|surface| carries_template(instructions, surface_prompt(surface)));
        assert!(
            is_compaction || is_sub_agent || is_dream || carries_a_compiled_prompt,
            "every request reaching a model carries the compiled prompt",
        );
        // CVL-FR-08: every request reaching a model offers the eight, in order, so
        // a turn that lost them on some path cannot land green.
        //
        // The seventh is the origin kind's business and is asserted where the
        // origin is known, exactly as the choice of prompt above is: this seam
        // sees a request and not the conversation it was assembled for, and a
        // request carries nothing that distinguishes a task turn from an
        // artifact one. What *is* checkable here is that the set is either the
        // nine or the nine followed by one proposal tool and never anything
        // else — which is what stops a tool being added to a turn without
        // anybody deciding it should be.
        // DLG-FR-DJSK: `delegate_tasks` stands before the MCP tools where the
        // turn can delegate, so it is left out of the sets below.
        let mut offered: Vec<&str> = request
            .tools
            .iter()
            .map(|tool| tool.name.as_str())
            .filter(|name| *name != super::delegate_tool::DELEGATE_TOOL_NAME)
            .collect();
        // MRT-FR-YTMG: a turn always reads an earlier discussion, and the tools
        // of the memory stand beside that one, before the MCP tools.
        if !request.tools.is_empty() {
            let reads = crate::tools::read_discussion::READ_DISCUSSION;
            assert!(offered.contains(&reads), "{offered:?}");
            offered.retain(|name| {
                *name != reads
                    && *name != crate::tools::memory_tools::RECALL
                    && !crate::tools::memory_tools::WRITING.contains(name)
            });
        }
        // CVL-FR-TJZI: the MCP tools of the project come after every tool of
        // the application, and the rules below hold for what comes before them.
        let first_mcp =
            offered.iter().position(|name| name.starts_with(crate::mcp::tool::NAME_PREFIX));
        if let Some(first) = first_mcp {
            assert!(
                offered[first..].iter().all(|name| name.starts_with(crate::mcp::tool::NAME_PREFIX)),
                "the MCP tools come last: {offered:?}",
            );
            offered.truncate(first);
        }
        // CVL-FR-08: the eleven every origin kind gets, in the order
        // `conversation_tools` names them.
        let common = vec![
            crate::tools::spec_search::NAME,
            crate::tools::file_read::NAME,
            crate::tools::task_search::NAME,
            crate::tools::task_read::NAME,
            crate::tools::note_search::NAME,
            crate::tools::document_search::NAME,
            crate::tools::document_get::NAME,
            crate::tools::skill_search::NAME,
            crate::tools::skill_list::NAME,
            crate::tools::skill_load::NAME,
            crate::tools::measure_document::NAME,
            crate::tools::ask_user_comment::NAME,
            // CVL-FR-08 / RDX-FR-DFXB: attached to every turn beside the gathering tools.
            crate::tools::request_document_export::NAME,
            // CVL-FR-08 / SSF-FR-DNZK: and so is the surface tool.
            crate::tools::show_surface::NAME,
            // CVL-FR-08 / VIM-FR-PPVO.
            crate::tools::view_image::NAME,
        ];
        // CVL-FR-08: a discussion origin gets `ask_discussion_questions` beside
        // the nine, and an anchored comment origin gets none of it. Which of the
        // two a turn is remains the origin kind's business and is asserted where
        // the origin is known; what is checkable here is that it never appears
        // anywhere but in this position.
        // CVL-FR-DPWP: in OpenSpec mode the three OpenSpec read tools follow the
        // common set, and in no other position.
        let mut with_openspec = common.clone();
        with_openspec.extend([
            crate::tools::openspec_list_specs::NAME,
            crate::tools::openspec_read_spec::NAME,
            crate::tools::openspec_list_changes::NAME,
        ]);
        let bases: Vec<Vec<&str>> = [common.clone(), with_openspec]
            .into_iter()
            .flat_map(|base| {
                let mut with_questions = base.clone();
                with_questions.push(crate::tools::ask_discussion_questions::NAME);
                [base, with_questions]
            })
            .collect();
        // CVL-FR-08: a task origin gets one proposal tool and an artifact origin
        // the other, and the two are never offered together.
        let permitted: Vec<Vec<&str>> = bases
            .into_iter()
            .flat_map(|base| {
                let mut with_draft = base.clone();
                with_draft.push(crate::tools::propose_task_changes::NAME);
                // CVL-FR-08 / PDM-FR-ZXQE: the diagram tool follows.
                with_draft.push(crate::tools::propose_diagram_changes::NAME);
                // CVL-FR-08: the decision tool of the same store follows.
                with_draft.push(crate::tools::decide_task_changes::NAME);
                let mut with_prompt = base.clone();
                with_prompt.push(crate::tools::propose_prompt_changes::NAME);
                with_prompt.push(crate::tools::propose_diagram_changes::NAME);
                with_prompt.push(crate::tools::decide_prompt_changes::NAME);
                // CVL-FR-EZKH: a change turn has the change tools.
                let mut with_change = base.clone();
                with_change.push(crate::tools::propose_change_edits::NAME);
                with_change.push(crate::tools::propose_new_change::NAME);
                // CVL-FR-XHKB: and asks the author for a run.
                with_change.push(crate::tools::request_change_action::NAME);
                with_change.push(crate::tools::decide_change_edits::NAME);
                [base, with_draft, with_prompt, with_change]
            })
            // CVL-FR-RWQB: every turn can also have the plan tools, in the
            // order of `plan_tools_for_turn`, while the delivery source allows
            // them.
            .flat_map(|set| {
                let mut with_plan = set.clone();
                with_plan.push(crate::tools::plan_issue_read::LIST_NAME);
                with_plan.push(crate::tools::plan_issue_read::SEARCH_NAME);
                with_plan.push(crate::tools::plan_issue_read::READ_NAME);
                with_plan.push(crate::tools::plan_issue_read::milestones::NAME);
                with_plan.push(crate::tools::propose_plan_changes::NAME);
                [set, with_plan]
            })
            // CVL-FR-HDQY: and the rest of the plan-work set, on every target,
            // after the plan tools: the HLD tools and
            // `propose_new_task` (`read_file` is among the common set). A
            // change turn has `propose_new_openspec_change` instead of it.
            .map(|mut set| {
                let change_turn = set.contains(&crate::tools::propose_new_change::NAME);
                set.extend([
                    crate::tools::factory_tools::READ_HLD_PART,
                    crate::tools::factory_tools::LIST_HLD_PARTS,
                    crate::tools::factory_tools::LIST_SPECIFICATIONS,
                    crate::tools::factory_tools::REPORT_HLD_CHECK,
                    crate::tools::factory_tools::NEW_REQUIREMENT_IDS,
                    crate::tools::create_document::NAME,
                ]);
                if !change_turn {
                    set.push(crate::tools::propose_new_task::NAME);
                }
                // CVL-FR-JQUM.
                set.push(crate::tools::read_ticket::NAME);
                set.push(crate::tools::list_unplanned_issues::NAME);
                set
            })
            .collect();
        // CVL-FR-ETSC, CVL-FR-PWEK, CVL-FR-VLIN, FTL-FR-GDOQ: a factory turn
        // has a set of its own, then `propose_run_start` and
        // `pause_factory_runs` on a surface of the floor slot, then
        // `show_decisions` and `show_work_queue` on the surface `floor`
        // (FTL-FR-CWDG, FTL-FR-NUDS), then
        // `propose_prompt_changes` and `propose_diagram_changes`, then the plan
        // tools.
        let mut permitted = permitted;
        let mut factory = vec![
            crate::tools::spec_search::NAME,
            crate::tools::task_search::NAME,
            crate::tools::task_read::NAME,
            crate::tools::note_search::NAME,
            crate::tools::document_search::NAME,
            crate::tools::document_get::NAME,
            crate::tools::skill_search::NAME,
            crate::tools::skill_list::NAME,
            crate::tools::skill_load::NAME,
            crate::tools::measure_document::NAME,
            crate::tools::ask_user_comment::NAME,
            crate::tools::ask_discussion_questions::NAME,
        ];
        let pause = crate::tools::factory_tools::PAUSE_FACTORY_RUNS;
        // FTL-FR-OOUJ: the six Factory tools; the HLD read tools follow the
        // plan tools (CVL-FR-HDQY).
        factory.extend([
            crate::tools::factory_tools::READ_FACTORY_BRIEF,
            crate::tools::factory_tools::READ_FACTORY_STATE,
            crate::tools::factory_tools::READ_FACTORY_INBOX,
            crate::tools::factory_tools::READ_FACTORY_SPEND,
            crate::tools::factory_tools::READ_RUN_FACTS,
            crate::tools::factory_tools::PROPOSE_QUEUE_CHANGE,
            // RTC-FR-ONAT.
            crate::tools::factory_tools::READ_TASK_COVERAGE,
            crate::tools::factory_tools::REPORT_TASK_COVERAGE,
        ]);
        let mut floor = factory.clone();
        floor.extend([
            crate::tools::factory_tools::PROPOSE_RUN_START,
            crate::tools::factory_tools::PROPOSE_FOCUS,
            pause,
            // FTL-FR-GDOQ: the tools of the Maintainer.
            crate::tools::factory_tools::READ_RUN_ACTIVITY,
            crate::tools::factory_tools::MESSAGE_RUN,
            crate::tools::factory_tools::RESTART_RUN_TURN,
            crate::tools::factory_tools::HOLD_ITEM,
            crate::tools::factory_tools::REVISE_FOLLOW_UP,
        ]);
        let mut dashboard = floor.clone();
        dashboard.extend([
            crate::tools::factory_tools::SHOW_DECISIONS,
            // FTL-FR-NUDS.
            crate::tools::factory_tools::SHOW_WORK_QUEUE,
            // CFT-FR-YXYG.
            crate::tools::conflict_tools::READ_CONFLICTS,
            crate::tools::conflict_tools::SUGGEST_CONFLICT_ANSWERS,
            // DRT-FR-DDAA.
            crate::tools::factory_tools::CHECK_DRIFT,
            crate::tools::factory_tools::REPORT_DRIFT,
            crate::tools::factory_tools::READ_DRIFT,
            crate::tools::factory_tools::REVISE_DRIFT,
        ]);
        // CVL-FR-ETSC: a comparison and a request from outside show no panel.
        let with_panel = |set: &Vec<&'static str>| {
            let mut set = set.clone();
            set.push(crate::tools::show_surface::NAME);
            set
        };
        let panels = [&factory, &floor, &dashboard].map(with_panel);
        for mut set in panels.into_iter().chain([factory]) {
            set.push(crate::tools::propose_prompt_changes::NAME);
            set.push(crate::tools::propose_diagram_changes::NAME);
            set.push(crate::tools::view_image::NAME);
            let mut with_plan = set.clone();
            with_plan.extend([
                crate::tools::plan_issue_read::LIST_NAME,
                crate::tools::plan_issue_read::SEARCH_NAME,
                crate::tools::plan_issue_read::READ_NAME,
                crate::tools::plan_issue_read::milestones::NAME,
                crate::tools::propose_plan_changes::NAME,
            ]);
            // CVL-FR-HDQY: `read_file`, the HLD tools, and
            // `propose_new_task` come last.
            let tail = [
                crate::tools::file_read::NAME,
                crate::tools::factory_tools::READ_HLD_PART,
                crate::tools::factory_tools::LIST_HLD_PARTS,
                crate::tools::factory_tools::LIST_SPECIFICATIONS,
                crate::tools::factory_tools::REPORT_HLD_CHECK,
                crate::tools::factory_tools::NEW_REQUIREMENT_IDS,
                crate::tools::create_document::NAME,
                crate::tools::propose_new_task::NAME,
                crate::tools::read_ticket::NAME,
                crate::tools::list_unplanned_issues::NAME,
            ];
            let mut set = set;
            set.extend(tail);
            with_plan.extend(tail);
            for set in [set, with_plan] {
                // FDS-FR-OLLE: a turn on a request from outside has fewer.
                let mut intake = set.clone();
                intake.retain(|name| !tool_wiring::WITHHELD_FROM_INTAKE.contains(name));
                permitted.extend([set, intake]);
            }
        }
        assert!(
            is_compaction || is_sub_agent || is_dream || permitted.contains(&offered),
            "every request offers the thirteen, then `ask_discussion_questions` on a discussion, then at most one proposal tool, and nothing else: {offered:?}",
        );
        // CVL-FR-30: asserted on every dispatch the suite makes rather than in
        // one test, so a request that lost the entries on some path, gained them
        // on a provider that does not serve them, or was offered one of the two
        // alone cannot land green.
        let native: Vec<&str> =
            request.native_tools.iter().map(|tool| tool.tool_type.as_str()).collect();
        // CVL-FR-30: the search alone, on OpenRouter and on Anthropic.
        // `web_fetch` is withheld (WFT-FR-16), so a request that carried it
        // would be one nobody decided to send.
        let expected: Vec<&str> = match endpoint.provider.as_str() {
            _ if is_compaction || is_dream => Vec::new(),
            crate::tools::web_search::PROVIDER => vec![crate::tools::web_search::ENTRY_TYPE],
            // WST-FR-IZIW
            crate::tools::web_search::ANTHROPIC => {
                vec![crate::tools::web_search::ANTHROPIC_ENTRY_TYPE]
            }
            _ => Vec::new(),
        };
        assert_eq!(
            native, expected,
            "a conversational request carries the search of its provider and nothing else",
        );
        self.seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((request.clone(), endpoint.clone()));
        self.exchanges.lock().unwrap_or_else(|e| e.into_inner()).push(exchange.to_vec());
        {
            let mut guard = self.concurrency.lock().unwrap_or_else(|e| e.into_inner());
            guard.0 += 1;
            guard.1 = guard.1.max(guard.0);
        }
        if !self.delay.is_zero() {
            std::thread::sleep(self.delay);
        }
        {
            let mut guard = self.concurrency.lock().unwrap_or_else(|e| e.into_inner());
            guard.0 -= 1;
        }
        let scripted = self
            .replies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()
            .unwrap_or(Err(FAIL_UNREACHABLE));
        match scripted {
            // The success path goes through rig's mock model and rig's own
            // request assembly, so the seam a test exercises is the seam
            // production uses.
            Ok(reply) => {
                let built = build_completion_request(request, exchange, endpoint);
                // CVL-FR-28: `rig`'s mock reports no usage, so a script that
                // names one stands in for a provider that does. Applied to what
                // `run_model` returned rather than replacing it, so the rest of
                // the reply still travels the production extraction.
                // LVT-FR-NVWR: a reader of the text gets it in parts, as from a stream.
                if let Some(sink) = super::live_text::stream::text_sink() {
                    let chars: Vec<char> = reply.text.chars().collect();
                    chars.chunks(7).for_each(|part| {
                        let text = part.iter().collect::<String>();
                        sink(super::live_text::stream::Said::Text(&text));
                    });
                }
                let scripted_usage = reply.usage;
                let scripted_native_usage = reply.native_usage;
                // CVL-FR-40 / CVL-FR-28: what a routing provider reports of the
                // call it carried, which `rig`'s mock has no shape for.
                let scripted_served_by = reply.served_by.clone();
                let scripted_prompt_tokens = reply.prompt_tokens;
                let scripted_response_model = reply.response_model.clone();
                // CVL-FR-31: the provider's own traffic, in the shape
                // `carry_openrouter` extracts it into. Applied to what
                // `run_model` returned rather than replacing it, so the rest of
                // the reply still travels the production extraction.
                // The id a provider names, or one derived from the round and
                // the call's position — which is what the production extraction
                // does, and which keeps ids unique across a growing exchange.
                let round = exchange.len();
                let scripted_native: Vec<NativeToolCall> = reply
                    .native
                    .iter()
                    .enumerate()
                    .map(|(index, call)| NativeToolCall {
                        id: call
                            .id
                            .clone()
                            .unwrap_or_else(|| format!("provider-tool-{round}-{index}")),
                        name: call.name.clone(),
                        arguments: call.arguments.clone(),
                        result: call.result.clone(),
                    })
                    .collect();
                let model = if reply.tools.is_empty() {
                    rig::test_utils::MockCompletionModel::text(reply.text)
                } else {
                    // The mock returns the assistant content verbatim, so the
                    // tool calls travel through `run_model`'s own extraction
                    // rather than around it.
                    use rig::completion::message::{AssistantContent, Reasoning};
                    let think = |text| AssistantContent::Reasoning(Reasoning::new(text));
                    let mut parts: Vec<_> = reply.thinking.iter().map(think).collect();
                    if !reply.text.is_empty() {
                        parts.push(rig::completion::message::AssistantContent::text(&reply.text));
                    }
                    for (index, (name, arguments)) in reply.tools.iter().enumerate() {
                        // CVL-FR-EKHH: a call has one id. A script that names
                        // a prefix gives the call at position `n` the id
                        // `{prefix}{n}`, as the Responses route gives its
                        // `call_id`.
                        let id = match &reply.call_id_prefix {
                            Some(prefix) => format!("{prefix}{index}"),
                            None => format!("call-{index}"),
                        };
                        let call = rig::completion::message::ToolCall::from_wire(
                            id,
                            rig::completion::message::ToolFunction::new(
                                rig::completion::message::ToolName::new(name.clone())
                                    .expect("a scripted tool has a name"),
                                arguments.clone(),
                            ),
                        );
                        parts.push(rig::completion::message::AssistantContent::ToolCall(call));
                    }
                    rig::test_utils::MockCompletionModel::from_turns([
                        rig::test_utils::MockTurn::from_contents(parts),
                    ])
                };
                block_on_with_timeout(
                    async move { rig_seam::run_model(model, built).await },
                    Duration::from_secs(5),
                )
                .map(|mut reply| {
                    if let Some(usage) = scripted_usage {
                        reply.input_tokens = Some(usage);
                    }
                    reply.native_calls = scripted_native;
                    reply.native_usage = scripted_native_usage;
                    if scripted_served_by.is_some() {
                        reply.served_by = scripted_served_by;
                    }
                    if scripted_prompt_tokens.is_some() {
                        reply.prompt_tokens = scripted_prompt_tokens;
                    }
                    if scripted_response_model.is_some() {
                        reply.response_model = scripted_response_model;
                    }
                    reply
                })
            }
            // A script names the failure it wants; the class follows from the
            // value, which is what keeps every existing script unchanged while
            // the seam carries CVL-FR-21's finer classification in production.
            // AGC-FR-RWPT: a scripted TLS refusal names a fixed host and cause.
            Err(FAIL_TLS_UNTRUSTED) => Err(CallFailure::tls_untrusted(
                crate::tls::TlsFailure::new(SCRIPTED_TLS_HOST, crate::tls::TlsCause::UnknownIssuer),
            )),
            Err(SCRIPTED_STRUCTURED) => Err(self
                .structured
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front()
                .expect("a structured error queued with push_structured")),
            Err(failure) => Err(CallFailure::from(failure)),
        }
    }
}

/// The test-only builders of [`TurnRegistry`]. The application builds one
/// registry with `new`, and these replace one collaborator each.
impl TurnRegistry {
    /// A registry whose backoff jitter is scripted. Test-only: the application
    /// wants a decorrelated delay and `new` already gives it one.
    pub fn with_jitter(mut self, jitter: Box<dyn JitterSource>) -> Self {
        self.jitter = jitter;
        self
    }

    /// A registry whose retry schedule is not the module's own. Test-only, for
    /// the same reason `with_jitter` is: what most of the suite wants is the
    /// retry *behaviour* without paying for the waits, and one test asserts the
    /// default schedule is exactly what CVL-FR-19 says.
    pub fn with_retry_policy(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    /// A registry reporting into a buffer other than the session's. Test-only:
    /// the application has one buffer and `new` already names it.
    pub fn reporting_into(mut self, buffer: &'static LogBuffer) -> Self {
        self.buffer = buffer;
        self
    }
}
