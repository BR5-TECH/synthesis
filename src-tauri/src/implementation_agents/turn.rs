//! What the application hands an implementation agent for one turn
//! (`IMA-implementation-agents.md` IMA-FR-PJWI).

/// EAC-FR-IRRD: the closed set of turn kinds a caller may name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TurnKind {
    /// A turn that does the work the prompt asks for (EAC-FR-IRRD).
    #[default]
    Work,
    /// A turn that judges what a work turn wrote.
    Review,
    /// A semantic-rebase turn, which serves a stream update. The one kind
    /// EAC-FR-41 masks.
    SemanticRebase,
    /// The turn of a merge run that reconciles the merge. It resolves the
    /// author's `work` selections and is not masked.
    MergeWork,
    /// The turn of a merge run that judges the reconciled merge. It resolves the
    /// author's `review` selections and is not masked.
    MergeReview,
    /// EAC-FR-IRRD / AIC-FR-TGJV: a turn that writes pull request text, such as
    /// the one turn of a PR summary run. It resolves the author's
    /// `pr_maintenance` selections and is not masked.
    PrMaintenance,
    /// GXD-FR-KOEX: the proof turn of `POD-proof-of-delivery.md`. It resolves
    /// the author's `work` selections and is not masked.
    Proof,
}

impl TurnKind {
    /// EAC-FR-HRTK: whether a CLI launch of this kind of turn attaches the
    /// served milestone tools.
    pub fn announces_milestones(self) -> bool {
        matches!(self, Self::Work | Self::Review | Self::MergeWork | Self::MergeReview)
    }

    /// The identifier `../core/AIC-agentic-integrations.md` holds an effort
    /// against, and the one a log record names.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Review => "review",
            Self::SemanticRebase => "semantic_rebase",
            Self::MergeWork => "merge_work",
            Self::MergeReview => "merge_review",
            Self::PrMaintenance => "pr_maintenance",
            Self::Proof => "proof",
        }
    }

    /// EAC-FR-IRRD: the identifier the author's model and effort selections are
    /// held against for this kind.
    ///
    /// A merge kind has no selection of its own: `merge_work` is a work turn and
    /// `merge_review` is a review turn, so each takes what the author chose for
    /// that kind of work.
    pub fn selection_key(self) -> &'static str {
        match self {
            Self::Work | Self::MergeWork | Self::Proof => "work",
            Self::Review | Self::MergeReview => "review",
            Self::SemanticRebase => "semantic_rebase",
            Self::PrMaintenance => "pr_maintenance",
        }
    }
}
