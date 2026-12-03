//! Repository marks follow registered paths across search, sorting, and refresh.
use crate::{Screen, list_selection};
use std::{collections::BTreeSet, path::PathBuf};

pub(crate) type Marks = list_selection::Mode<BTreeSet<PathBuf>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BatchAction {
    Fetch,
    Update(BranchAction),
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BranchAction {
    Pull,
    Push,
    Sync,
}
impl BranchAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pull => i18n::tr!(RepositoryBatchPull),
            Self::Push => i18n::tr!(RepositoryBatchPush),
            Self::Sync => i18n::tr!(RepositoryBatchSync),
        }
    }
}

pub(crate) enum Edit {
    Toggle(PathBuf),
    Add(Vec<PathBuf>),
    Clear,
}

impl Screen {
    pub(crate) fn visible_repository_paths(&self) -> Vec<PathBuf> {
        self.rows().into_iter().map(|row| row.path).collect()
    }

    pub(crate) fn edit_repository_marks(&mut self, edit: Edit) {
        let marks = self.repository_marks.begin();
        match edit {
            Edit::Toggle(path) => {
                if !marks.remove(&path) {
                    marks.insert(path);
                }
            }
            Edit::Add(paths) => marks.extend(paths),
            Edit::Clear => marks.clear(),
        }
    }

    pub(crate) fn toggle_visible_repository_marks(&mut self) {
        let visible = self.visible_repository_paths();
        let marks = self.repository_marks.begin();
        if visible.iter().all(|path| marks.contains(path)) {
            for path in visible {
                marks.remove(&path);
            }
        } else {
            marks.extend(visible);
        }
    }
}
