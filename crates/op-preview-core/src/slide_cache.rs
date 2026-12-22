use crate::session::{PreviewSession, ResetSeed};
use jian_core::layout::measure::MeasureBackend;
use jian_ops_schema::{motion::MotionPreference, node::PenNode, PenDocument};
use op_editor_core::{EditorState, PenNodeExt};
use op_preview_contracts::PreviewHostCapabilities;
use std::{collections::VecDeque, rc::Rc};

const RECENT_SLIDES: usize = 3;

pub(crate) struct SlideCache {
    shell: PenDocument,
    recent: VecDeque<PreviewSession>,
    fonts: u64,
}

impl SlideCache {
    pub(crate) fn clear(&mut self) {
        self.recent.clear();
    }

    fn build(&self, seed: &ResetSeed, board: &str, now_ms: u64) -> Option<PreviewSession> {
        let doc = &seed.document;
        let roots = doc
            .pages
            .as_ref()
            .and_then(|pages| pages.get(seed.active_page_index))
            .map_or(doc.children.as_slice(), |page| page.children.as_slice());
        let node = roots.iter().find(|node| node.id_str() == board)?;
        let mut focused = self.shell.clone();
        let slice = std::slice::from_ref(node);
        focused.children = if op_editor_core::ref_resolve::roots_have_refs(slice) {
            op_editor_core::ref_resolve::resolve_refs_for_canvas_roots(slice, doc)
        } else {
            vec![node.clone()]
        };
        let session = PreviewSession::enter_with_host_motion_preference(
            &focused,
            seed.canvas_size,
            &seed.active_theme,
            0,
            seed.preserve_authored_geometry,
            true,
            seed.measure.clone(),
            seed.host_capabilities,
            seed.host_motion_preference,
            now_ms,
        )
        .ok()?;
        session.root_scene_rect(board)?;
        Some(session)
    }
}

impl PreviewSession {
    pub fn enter_large_deck(
        state: &EditorState,
        index: usize,
        canvas_size: (f32, f32),
        measure: Rc<dyn MeasureBackend>,
        host_capabilities: PreviewHostCapabilities,
        host_motion_preference: MotionPreference,
        now_ms: u64,
    ) -> Option<Self> {
        let doc = &state.doc;
        if doc.is_responsive()
            || doc.app.is_some()
            || doc.routes.is_some()
            || doc.state.is_some()
            || doc.lifecycle.is_some()
            || doc.logic_modules.is_some()
        {
            return None;
        }
        let boards: Vec<_> = state
            .active_children()
            .iter()
            .filter(|node| matches!(node, PenNode::Frame(_)))
            .collect();
        if boards.len() < 8 {
            return None;
        }
        let board = boards.get(index)?.id_str();
        let mut document = doc.clone();
        let pages = document.pages.take();
        let children = std::mem::take(&mut document.children);
        let cache = SlideCache {
            shell: document.clone().into_inner(),
            recent: VecDeque::new(),
            fonts: op_pen_loader::current_font_generation(),
        };
        document.pages = pages;
        document.children = children;
        let seed = ResetSeed {
            document: document.into_inner(),
            canvas_size,
            active_theme: state.ui.variables.active_theme.clone(),
            active_page_index: state.ui.active_page_index,
            preserve_authored_geometry: state.editor_ui.preserve_authored_geometry,
            presenting: true,
            measure,
            host_capabilities,
            host_motion_preference,
        };
        let mut session = cache.build(&seed, board, now_ms)?;
        session.reset_seed = seed;
        session.slide_cache = Some(Box::new(cache));
        Some(session)
    }

    pub(crate) fn switch_slide(&mut self, board: &str, now_ms: u64) {
        let Some(cache) = &mut self.slide_cache else {
            return;
        };
        let fonts = op_pen_loader::current_font_generation();
        if cache.fonts != fonts {
            cache.clear();
            cache.fonts = fonts;
        }
        let next = cache
            .recent
            .iter()
            .position(|session| session.root_scene_rect(board).is_some())
            .and_then(|index| cache.recent.remove(index))
            .or_else(|| cache.build(&self.reset_seed, board, now_ms));
        let Some(mut next) = next else {
            let seed = &self.reset_seed;
            if let Ok(mut full) = Self::enter_with_host_motion_preference(
                &seed.document,
                seed.canvas_size,
                &seed.active_theme,
                seed.active_page_index,
                seed.preserve_authored_geometry,
                true,
                seed.measure.clone(),
                seed.host_capabilities,
                self.host_motion_preference,
                now_ms,
            ) {
                if full.root_scene_rect(board).is_some() {
                    full.asset_source_identity = self.asset_source_identity;
                    full.show_slide(board, now_ms);
                    *self = full;
                }
            }
            return;
        };
        next.asset_source_identity = self.asset_source_identity;
        next.host_motion_preference = self.host_motion_preference;
        std::mem::swap(&mut next.reset_seed, &mut self.reset_seed);
        let mut deck = self.slide_cache.take().unwrap();
        let previous = std::mem::replace(self, next);
        deck.recent.push_front(previous);
        deck.recent.truncate(RECENT_SLIDES);
        self.slide_cache = Some(deck);
        self.replay_motion(now_ms);
    }

    pub(crate) fn reset_current_slide(&mut self) -> bool {
        let Some((board, _)) = self.framed_root() else {
            return false;
        };
        let Some(cache) = &mut self.slide_cache else {
            return false;
        };
        cache.clear();
        let Some(mut next) = cache.build(&self.reset_seed, &board, self.last_now_ms) else {
            return false;
        };
        next.asset_source_identity = self.asset_source_identity;
        next.host_motion_preference = self.host_motion_preference;
        next.slide_cache = self.slide_cache.take();
        std::mem::swap(&mut next.reset_seed, &mut self.reset_seed);
        *self = next;
        self.begin_lifecycle(self.last_now_ms);
        true
    }
}
