//! Repository and settings navigation.
use super::super::*;
use super::scroll_key;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
impl Screen {
    pub(crate) fn navigate(&mut self, key: KeyEvent, root: &Cancel) -> Result<bool> {
        if key.code == KeyCode::Esc
            && self.repository_list_active()
            && self.repository_marks.active()
        {
            self.repository_marks.finish();
            return Ok(false);
        }
        match key.code {
            KeyCode::F(1) => {
                self.open_page(Page::Help);
                return Ok(false);
            }
            KeyCode::Esc => {
                self.return_to_view();
                return Ok(false);
            }
            KeyCode::Left if self.page != Page::Detail => {
                self.return_to_view();
                return Ok(false);
            }
            _ => {}
        }
        match self.page {
            Page::Repositories => {
                let count = self.rows().len();
                match key.code {
                    KeyCode::Up => self.select(self.selected().saturating_sub(1)),
                    KeyCode::Down => self.select(self.selected().saturating_add(1)),
                    KeyCode::PageDown => self.select(self.selected().saturating_add(10)),
                    KeyCode::PageUp => self.select(self.selected().saturating_sub(10)),
                    KeyCode::Home => self.select(0),
                    KeyCode::End => self.select(count.saturating_sub(1)),
                    KeyCode::Char(' ') | KeyCode::Insert if self.repository_marks.active() => {
                        if let Some(path) = self.selected_path() {
                            self.edit_repository_marks(
                                crate::repository_list::selection::Edit::Toggle(path),
                            );
                        }
                    }
                    KeyCode::Enter if self.repository_marks.active() => {
                        return self.activate(
                            Action::RepositoryBatchMenu,
                            self.selected_path(),
                            self.copy_selection(),
                            root,
                        );
                    }
                    KeyCode::Enter | KeyCode::Right if count > 0 => {
                        if let Some(path) = self.selected_path() {
                            self.open_repository(path);
                        }
                    }
                    _ => {}
                }
            }
            Page::Configuration(section) => match key.code {
                KeyCode::Up => self.setting_selected = self.setting_selected.saturating_sub(1),
                KeyCode::Down => {
                    self.setting_selected = (self.setting_selected + 1).min(
                        section
                            .items(&self.snapshot, &self.config.ai)
                            .len()
                            .saturating_sub(1),
                    )
                }
                KeyCode::Enter | KeyCode::Right => {
                    if let Some(item) = section
                        .items(&self.snapshot, &self.config.ai)
                        .get(self.setting_selected)
                    {
                        return self.activate_setting(*item, root);
                    }
                }
                _ => scroll_key(&mut self.scroll, key),
            },
            Page::Detail => {
                use crate::focus::Direction;
                let session = self.workspace.session_mut().expect("repository panes");
                match (key.code, key.modifiers) {
                    (KeyCode::Up, KeyModifiers::NONE) => {
                        session.selection = session.selection.towards(Direction::Up)
                    }
                    (KeyCode::Down, KeyModifiers::NONE) => {
                        session.selection = session.selection.towards(Direction::Down)
                    }
                    (KeyCode::Left, KeyModifiers::NONE) => {
                        let next = session.selection.towards(Direction::Left);
                        if next == session.selection {
                            self.follow_breadcrumb(
                                crate::navigation::breadcrumbs::Destination::Home,
                            );
                        } else {
                            session.selection = next;
                        }
                    }
                    (KeyCode::Right, KeyModifiers::NONE) => {
                        session.selection = session.selection.towards(Direction::Right)
                    }
                    (KeyCode::Enter, KeyModifiers::NONE) => {
                        let section = session.selection;
                        self.switch_repository_section(section);
                    }
                    _ => {}
                }
            }
            Page::View(_) => {}
            Page::Help => scroll_key(&mut self.scroll, key),
        }
        Ok(false)
    }
    pub(super) fn scroll_overview(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::End => self.scroll = usize::MAX,
            KeyCode::PageUp | KeyCode::PageDown => {
                if let Some((area, _)) = self
                    .workspace_areas
                    .iter()
                    .find(|(_, section)| *section == crate::workspace::Section::Overview)
                {
                    let height = usize::from(area.height.saturating_sub(2));
                    self.scroll = if key.code == KeyCode::PageUp {
                        self.scroll.saturating_sub(height)
                    } else {
                        self.scroll.saturating_add(height)
                    };
                }
            }
            _ => scroll_key(&mut self.scroll, key),
        }
    }
}
