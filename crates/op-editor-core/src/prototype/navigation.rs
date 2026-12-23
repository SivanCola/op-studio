use super::*;
use crate::Viewport;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endpoint {
    Source,
    Target,
}

impl Endpoint {
    pub fn id(self, link: &Link) -> &NodeId {
        match self {
            Self::Source => &link.source,
            Self::Target => &link.target,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LinkNavigation {
    pub endpoint: Endpoint,
    started: u64,
    duration: u64,
    from: Viewport,
    to: Viewport,
    last: Viewport,
    page: usize,
    revision: u64,
    generation: u64,
}

impl LinkNavigation {
    pub fn highlight(&self, now: u64) -> f32 {
        let elapsed = now.saturating_sub(self.started);
        if elapsed < self.duration {
            return 0.;
        }
        if self.duration == 0 {
            return 1.;
        }
        ((self.duration + 850).saturating_sub(elapsed) as f32 / 350.).min(1.)
    }
}

impl EditorState {
    pub fn navigate_connection(&mut self, endpoint: Endpoint, delta: [f32; 2], now: u64) {
        let from = self.viewport;
        let to = Viewport {
            pan_x: from.pan_x + delta[0],
            pan_y: from.pan_y + delta[1],
            ..from
        };
        if !to.pan_x.is_finite() || !to.pan_y.is_finite() {
            return;
        }
        let duration = if self.editor_ui.reduced_motion || from == to {
            0
        } else {
            250
        };
        let flight = LinkNavigation {
            endpoint,
            started: now,
            duration,
            from,
            to,
            last: from,
            page: self.ui.active_page_index,
            revision: self.document_revision(),
            generation: self.document_generation(),
        };
        let ui = &mut self.editor_ui.prototype;
        ui.hover = None;
        ui.expanded_note = None;
        ui.selected_waypoint = None;
        ui.navigation = Some(flight);
        self.tick_connection_navigation(now);
    }

    pub fn tick_connection_navigation(&mut self, now: u64) {
        let Some(mut flight) = self.editor_ui.prototype.navigation.take() else {
            return;
        };
        let Some(selected) = self.editor_ui.prototype.selected.as_ref() else {
            return;
        };
        if self.viewport != flight.last
            || self.ui.active_page_index != flight.page
            || self.document_revision() != flight.revision
            || self.document_generation() != flight.generation
            || !self.selection.is_empty()
            || self.editor_ui.prototype.drag.is_some()
            || self.ui.layer_rename.is_some()
            || self.editor_ui.preview.mode
            || self.editor_ui.home.visible
            || self.editor_ui.workspace.visible
            || !self.editor_ui.connection_visibility().shows(selected)
        {
            return;
        }
        let elapsed = now.saturating_sub(flight.started);
        if elapsed >= flight.duration || self.editor_ui.reduced_motion {
            self.viewport = flight.to;
        } else {
            let progress = elapsed as f32 / flight.duration as f32;
            let ease = progress * progress * (3. - 2. * progress);
            self.viewport.pan_x = flight.from.pan_x + (flight.to.pan_x - flight.from.pan_x) * ease;
            self.viewport.pan_y = flight.from.pan_y + (flight.to.pan_y - flight.from.pan_y) * ease;
        }
        if elapsed < flight.duration + 850 {
            flight.last = self.viewport;
            self.editor_ui.prototype.navigation = Some(flight);
        }
    }
}
