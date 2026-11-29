//! Repository snapshots share a file list and diff viewport in both inspection layouts.
mod files;
mod message;
mod preview;
use super::*;
use crate::inspection::{Arrangement, Focus, Session};

fn file_panels(area: Rect, wide: bool) -> Vec<(Rect, Focus)> {
    if !wide {
        return vec![(area, Focus::Files)];
    }
    let columns = Layout::horizontal([
        Constraint::Length((area.width / 3).clamp(24, 42)),
        Constraint::Min(0),
    ])
    .split(area);
    vec![(columns[0], Focus::Files), (columns[1], Focus::Preview)]
}

pub(crate) fn areas(area: Rect, commit: &Session) -> Vec<(Rect, Focus)> {
    let wide = area.width >= 100 && area.height >= 10;
    match commit.arrangement {
        Arrangement::Maximized => return vec![(area, commit.focus)],
        Arrangement::FilePreview => return file_panels(area, wide),
        Arrangement::Tiled => {}
    }
    let header = (area.height / 3)
        .clamp(if wide { 6 } else { 4 }, 9)
        .min(message::desired_height(commit, area.width))
        .min(area.height.saturating_sub(3));
    let rows = Layout::vertical([Constraint::Length(header), Constraint::Min(0)]).split(area);
    std::iter::once((rows[0], Focus::Message))
        .chain(file_panels(rows[1], wide))
        .filter(|(area, _)| !area.is_empty())
        .collect()
}
pub(super) fn render(
    frame: &mut Frame,
    area: Rect,
    commit: &mut Session,
    options: crate::diff::Options,
    icons: crate::file_icons::Display,
    hits: &mut crate::pointer::Map,
) {
    let parts = areas(area, commit);
    if !parts.iter().any(|(_, focus)| *focus == commit.focus) {
        commit.focus = Focus::Files;
    }
    for (panel, focus) in parts {
        match focus {
            Focus::Message => message::render(frame, panel, commit, hits),
            Focus::Files => files::render(frame, panel, commit, icons, hits),
            Focus::Preview => preview::render(frame, panel, commit, options, hits),
        }
        if focus == commit.focus {
            highlight_border(frame, panel);
        } else {
            inactive_selection(frame, panel);
        }
    }
}
