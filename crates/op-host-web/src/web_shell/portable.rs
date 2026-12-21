//! A local-only, embeddable instance of the same editor as the hosted shell.
//! Host applications exchange canonical documents directly, without a daemon,
//! a parent message listener, a desktop installation or account credentials.
use std::{cell::RefCell, rc::Rc};

use js_sys::{Object, Reflect, Uint8Array};
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurface;
use wasm_bindgen::prelude::*;

use super::{inner::ShellInner, mount};
use crate::{
    document_json::{parse_document_json, with_borrowed_parsed_document},
    file_actions::{serialize_save_payload, SavePayloadTarget},
    repaint_ctx::RepaintContext,
};

thread_local! {
    // Each host page owns one editor for its entire lifetime.
    static ASSETS: RefCell<Option<Object>> = const { RefCell::new(None) };
}

/// Outer None is the normal HTTP host. A missing portable asset stays offline.
pub(crate) fn read_asset(url: &str) -> Option<Option<Vec<u8>>> {
    ASSETS.with(|slot| {
        let assets = slot.borrow();
        let assets = assets.as_ref()?;
        let data = url.split_once("/pkg/assets/").and_then(|(_, suffix)| {
            let key = suffix.split(['?', '#']).next()?;
            let bytes = Reflect::get(assets, &JsValue::from_str(key)).ok()?;
            bytes
                .dyn_into::<Uint8Array>()
                .ok()
                .map(|bytes| bytes.to_vec())
        });
        Some(data)
    })
}

#[wasm_bindgen]
pub struct PortableCanvas {
    inner: Rc<RefCell<ShellInner>>,
}

fn busy() -> JsValue {
    JsValue::from_str("Canvas is busy")
}

#[wasm_bindgen]
pub async fn mount_portable(canvas_id: String, assets: Object) -> Result<PortableCanvas, JsValue> {
    ASSETS.with(|slot| {
        let mut existing = slot.borrow_mut();
        if existing.is_some() {
            return Err(JsValue::from_str(
                "Only one portable canvas per page is supported",
            ));
        }
        *existing = Some(assets);
        Ok(())
    })?;
    let inner = mount::mount_editor(canvas_id, true).await?;
    Ok(PortableCanvas { inner })
}

#[wasm_bindgen]
impl PortableCanvas {
    /// Validate the complete file, including its image table, before replacing anything.
    pub fn open(&self, json: &str) -> Result<(), JsValue> {
        let parsed = parse_document_json(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        with_borrowed_parsed_document(&self.inner, parsed, |b, doc, meta| {
            let state = b.host.editor_state_mut();
            state.replace_document(doc);
            op_pen_loader::apply_editor_meta_or_legacy_fallback(state, meta);
            state.editor_ui.home.visible = false;
            state.chat.minimize();
            b.host.force_rotate_layer_panel_owner();
            b.host.mark_editor_state_dirty();
            b.host.arm_missing_fonts_detection();
            let (w, h) = b.viewport_size();
            b.host.fit_content_to_viewport(w, h);
            b.repaint();
        })
        .ok_or_else(busy)
    }

    pub fn snapshot(&self) -> Result<String, JsValue> {
        let b = self.inner.try_borrow().map_err(|_| busy())?;
        serialize_save_payload(b.host.editor_state(), SavePayloadTarget::BrowserDownload)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Apply a committed revision without replacing the receiving camera.
    pub fn apply_shared(&self, json: &str) -> Result<(), JsValue> {
        let parsed = parse_document_json(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        with_borrowed_parsed_document(&self.inner, parsed, |b, doc, meta| {
            let state = b.host.editor_state_mut();
            let node_ids = state.selection.set.clone();
            let page_id = state
                .doc
                .pages
                .as_ref()
                .and_then(|pages| pages.get(state.ui.active_page_index))
                .map(|page| page.id.clone());
            state.replace_document_with_undo(doc);
            op_pen_loader::apply_editor_meta_or_legacy_fallback(state, meta);
            if let Some(index) = page_id.and_then(|id| {
                state
                    .doc
                    .pages
                    .as_ref()?
                    .iter()
                    .position(|page| page.id == id)
            }) {
                state.set_active_page(index);
            }
            state.apply(op_editor_core::command::EditorCommand::SetSelectionSet { node_ids });
            state.editor_ui.home.visible = false;
            b.host.force_rotate_layer_panel_owner();
            b.host.mark_editor_state_dirty();
            b.host.arm_missing_fonts_detection();
            b.repaint();
        })
        .ok_or_else(busy)
    }

    /// Selection is shared separately from authored content and undo history.
    pub fn follow_selection(&self, page: usize, ids: &str) -> Result<(), JsValue> {
        use op_editor_core::{command::EditorCommand, node_id::NodeId};
        let ids: Vec<String> =
            serde_json::from_str(ids).map_err(|_| JsValue::from_str("Invalid selection"))?;
        let mut b = self.inner.try_borrow_mut().map_err(|_| busy())?;
        let state = b.host.editor_state_mut();
        if state.set_active_page(page) {
            let node_ids = ids.into_iter().map(NodeId::new).collect();
            state.apply(EditorCommand::SetSelectionSet { node_ids });
            b.host.mark_editor_state_dirty();
            b.repaint();
        }
        Ok(())
    }

    pub fn status(&self) -> Result<String, JsValue> {
        let b = self.inner.try_borrow().map_err(|_| busy())?;
        let state = b.host.editor_state();
        let ids: Vec<&str> = state.selection.set.iter().map(|id| id.as_str()).collect();
        Ok(serde_json::json!({
            "generation":state.document_generation(),
            "revision":state.document_revision(),
            "pageIndex":state.ui.active_page_index,
            "selection":ids,
            "layersOpen":state.editor_ui.sidebar_open,
            "inspectorOpen":state.right_rail_visible(),
            "editing":state.active_text_input().is_some()
                || state.ui.pen_in_progress.is_some()
                || state.ui.pending_color_history.is_some(),
            "zoom":state.viewport.zoom,
            "panX":state.viewport.pan_x,
            "panY":state.viewport.pan_y,
        })
        .to_string())
    }

    /// Override editor chrome without changing the user's design variables.
    pub fn set_theme(&self, dark: bool) -> Result<(), JsValue> {
        let mut b = self.inner.try_borrow_mut().map_err(|_| busy())?;
        let mode = if dark {
            op_editor_core::ThemeMode::Dark
        } else {
            op_editor_core::ThemeMode::Light
        };
        crate::web_settings::theme::set_host_override(b.host.editor_state_mut(), mode);
        b.host.mark_editor_state_dirty();
        b.repaint();
        Ok(())
    }

    /// Explicitly requested by the compact host. Selecting a layer can
    /// introduce a right rail that did not exist at the initial fit.
    pub fn fit_panel(&self, width_only: bool, collapse_layers: bool) -> Result<(), JsValue> {
        use op_editor_ui::widgets::{host_canvas_geometry::canvas_rect, missing_fonts_notice};
        let mut b = self.inner.try_borrow_mut().map_err(|_| busy())?;
        let (w, h) = b.viewport_size();
        if collapse_layers {
            b.host.editor_state_mut().editor_ui.sidebar_open = false;
        }
        b.host.host_refresh_layout_scene();
        let (state, scene) = b.host.host_state_and_scene_mut();
        if let Some(bounds) = scene.content_bounds() {
            let fit = missing_fonts_notice::fit_canvas_rect(state, w, h);
            if let Some(mut view) =
                super::panel_fit::frame_panel(bounds, fit.size.x, fit.size.y, width_only)
            {
                view.pan_y += fit.origin.y - canvas_rect(state, w, h).origin.y;
                state.viewport = view;
            }
        }
        b.host.host_mark_dirty();
        b.repaint();
        Ok(())
    }

    pub fn fit(&self) -> Result<(), JsValue> {
        let mut b = self.inner.try_borrow_mut().map_err(|_| busy())?;
        let (w, h) = b.viewport_size();
        b.host.fit_content_to_viewport(w, h);
        b.repaint();
        Ok(())
    }
}
