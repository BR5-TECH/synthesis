//! The roots a conversation turn reads.

/// The roots a turn reads (AGC-FR-06, `CMS-comments-storage.md` CMS-FR-01).
///
/// `worktree` is the active worktree, which holds the material under discussion
/// — an artifact. `synthesis` is the synthesis root, which holds a draft and a
/// note (`SBS-synthesis-branch-storage.md` SBS-FR-HQEU). `store` is the
/// repository machine store, which holds the conversation itself and its
/// attachments (`RMS-repository-machine-storage.md` RMS-FR-MVDU). They are
/// carried as one value so no builder can read a conversation from a worktree,
/// or material from a store, by picking the wrong parameter.
#[derive(Clone, Copy)]
pub struct Roots<'a> {
    pub worktree: &'a crate::fs::RootFs,
    pub synthesis: &'a crate::fs::RootFs,
    pub store: &'a crate::fs::RootFs,
}

/// [`Roots`] owned, for a value that outlives the call that built it — a turn's
/// plan, and a tool bound to a conversation for the whole of a turn.
#[derive(Clone)]
pub struct OwnedRoots {
    pub worktree: crate::fs::RootFs,
    pub synthesis: crate::fs::RootFs,
    pub store: crate::fs::RootFs,
}

impl OwnedRoots {
    /// The roots of a project that has no `synthesis` branch: the synthesis root
    /// is the worktree.
    pub fn new(worktree: crate::fs::RootFs, store: crate::fs::RootFs) -> OwnedRoots {
        OwnedRoots { synthesis: worktree.clone(), worktree, store }
    }

    /// The same roots with the synthesis root named.
    pub fn with_synthesis(mut self, synthesis: crate::fs::RootFs) -> OwnedRoots {
        self.synthesis = synthesis;
        self
    }

    pub fn borrowed(&self) -> Roots<'_> {
        Roots { worktree: &self.worktree, synthesis: &self.synthesis, store: &self.store }
    }
}

impl<'a> Roots<'a> {
    /// The roots of a project that has no `synthesis` branch: the synthesis root
    /// is the worktree.
    pub fn new(worktree: &'a crate::fs::RootFs, store: &'a crate::fs::RootFs) -> Roots<'a> {
        Roots { worktree, synthesis: worktree, store }
    }

    /// The same roots with the synthesis root named.
    pub fn with_synthesis(mut self, synthesis: &'a crate::fs::RootFs) -> Roots<'a> {
        self.synthesis = synthesis;
        self
    }

    /// The pair a test builds over one temporary directory, which serves as
    /// both the worktree and the store.
    #[cfg(test)]
    pub fn same(root: &'a crate::fs::RootFs) -> Roots<'a> {
        Roots { worktree: root, synthesis: root, store: root }
    }

    pub fn owned(&self) -> OwnedRoots {
        OwnedRoots {
            worktree: self.worktree.clone(),
            synthesis: self.synthesis.clone(),
            store: self.store.clone(),
        }
    }
}
