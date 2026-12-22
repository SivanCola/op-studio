use jian_ops_schema::PenDocument;
use op_editor_ui::layout_scene::LayoutScene;
use std::collections::VecDeque;

const MAX_SCENES: usize = 4;
const MIN_ROUTED_PAGES: usize = 8;

pub(crate) struct ScreenCache {
    pub paint: PenDocument,
    pub layout: PenDocument,
    index: usize,
    scenes: VecDeque<(usize, LayoutScene)>,
    fonts: u64,
}

fn page_shell(source: &mut PenDocument) -> PenDocument {
    let pages = source.pages.as_mut().unwrap();
    let children: Vec<_> = pages
        .iter_mut()
        .map(|page| std::mem::take(&mut page.children))
        .collect();
    let shell = source.clone();
    for (page, nodes) in source.pages.as_mut().unwrap().iter_mut().zip(children) {
        page.children = nodes;
    }
    shell
}

impl ScreenCache {
    pub fn entry_source(layout: &mut PenDocument) -> Option<PenDocument> {
        use jian_ops_schema::node::PenNode;
        fn needs_compat(nodes: &[PenNode]) -> bool {
            nodes.iter().any(|node| {
                node.motion_declarations().1.is_some()
                    || jian_ops_schema::promote::widget_kind_for(node).is_some()
                    || node.children_ref().is_some_and(needs_compat)
            })
        }
        if layout.is_responsive() || layout.pages.as_ref()?.len() < MIN_ROUTED_PAGES {
            return None;
        }
        let mut entry = page_shell(layout);
        for (index, (target, source)) in entry
            .pages
            .as_mut()?
            .iter_mut()
            .zip(layout.pages.as_ref()?)
            .enumerate()
        {
            if index == 0 || needs_compat(&source.children) {
                target.children.clone_from(&source.children);
            }
        }
        Some(entry)
    }

    pub fn new(paint: &mut PenDocument, layout: &mut PenDocument) -> Option<Self> {
        let pages = paint.pages.as_ref()?;
        let geometry = layout.pages.as_ref()?;
        if pages.len() < MIN_ROUTED_PAGES
            || paint.is_responsive()
            || layout.is_responsive()
            || pages.len() != geometry.len()
            || !pages
                .iter()
                .zip(geometry)
                .all(|(left, right)| left.id == right.id)
        {
            return None;
        }
        let mut cache = Self {
            paint: page_shell(paint),
            layout: page_shell(layout),
            index: 0,
            scenes: VecDeque::new(),
            fonts: op_pen_loader::current_font_generation(),
        };
        cache.focus(paint, layout, 0);
        Some(cache)
    }

    pub fn focus(&mut self, paint: &PenDocument, layout: &PenDocument, index: usize) {
        for (target, source) in [(&mut self.paint, paint), (&mut self.layout, layout)] {
            let pages = target.pages.as_mut().unwrap();
            pages[self.index].children = Vec::new();
            pages[index].children = source.pages.as_ref().unwrap()[index].children.clone();
        }
        let page = &mut self.paint.pages.as_mut().unwrap()[index];
        if page.children.is_empty() {
            page.children
                .clone_from(&self.layout.pages.as_ref().unwrap()[index].children);
        }
        self.index = index;
    }

    pub fn invalidate_images(&mut self, paint: &PenDocument, layout: &PenDocument) {
        self.scenes.clear();
        self.focus(paint, layout, self.index);
    }

    pub fn scene(
        &mut self,
        build: impl FnOnce(&PenDocument, &PenDocument) -> LayoutScene,
    ) -> LayoutScene {
        let fonts = op_pen_loader::current_font_generation();
        if fonts != self.fonts {
            self.scenes.clear();
            self.fonts = fonts;
        }
        let scene = match self
            .scenes
            .iter()
            .position(|(index, _)| *index == self.index)
        {
            Some(slot) => self.scenes.remove(slot).unwrap().1,
            None => build(&self.paint, &self.layout),
        };
        self.scenes.push_front((self.index, scene.clone()));
        self.scenes.truncate(MAX_SCENES);
        scene
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PreviewSession;
    use op_editor_core::PenNodeExt;
    use serde_json::json;

    fn fixture() -> PenDocument {
        let screens = (0..12).map(|index| {
            let route = if index == 0 { "/".to_owned() } else { format!("/page{index}") };
            json!({"id": format!("root{index}"), "type":"frame", "name":format!("Screen {index}"),
                "screen":route, "x":index * 500, "width":320 + index, "height":600,
                "children":[{"type":"rectangle", "id":format!("item{index}"),"width":100,"height":40}]})
        }).collect::<Vec<_>>();
        serde_json::from_value(json!({"version":"1.1","children":screens})).unwrap()
    }

    #[test]
    fn large_routes_keep_indices_and_only_mount_active_children() {
        let mut session = PreviewSession::enter(
            &fixture(),
            (1024.0, 768.0),
            &Default::default(),
            0,
            false,
            false,
            op_pen_loader::layout_measure_backend(),
            0,
        )
        .unwrap();
        assert_eq!(session.screen_labels()[10], "Screen 10");
        let app = session.app.as_ref().unwrap();
        assert!(app.promoted_doc.pages.as_ref().unwrap()[10]
            .children
            .is_empty());
        let entries = session.screen_switcher_entries();
        for (step, index) in [11, 1, 11, 0, 6, 7, 8, 9, 1].into_iter().enumerate() {
            session.navigate_to_screen(&entries[index].0);
            assert!(session.reconcile((step as u64 + 1) * 1000).switched);
            assert_eq!(session.current_screen_index(), Some(index));
            assert_eq!(session.scene.active_page_index, index);
            assert_eq!(session.scene.pages.len(), entries.len());
            assert_eq!(
                session.scene.active_page().unwrap().children[0].id,
                format!("root{index}")
            );
            assert_eq!(
                session.framed_root().unwrap().1.size.x,
                320.0 + index as f32
            );
            let pages = session
                .runtime
                .document
                .as_ref()
                .unwrap()
                .schema
                .pages
                .as_ref()
                .unwrap();
            assert_eq!(pages[0].children[0].base().id, format!("root{index}"));
            assert!(pages[1..].iter().all(|page| page.children.is_empty()));
            let cache = session.app.as_ref().unwrap().cache.as_ref().unwrap();
            assert!(cache.scenes.len() <= MAX_SCENES);
        }
    }

    #[test]
    fn lazy_screens_keep_legacy_widget_promotion_and_validation() {
        let (projection, _) = jian_ops_schema::screen_projection::project_screens(&fixture());
        let (mut layout, _) = projection.unwrap();
        layout.pages.as_mut().unwrap()[5].children[0]
            .base_mut()
            .role = Some("input".into());
        let entry = ScreenCache::entry_source(&mut layout).unwrap();
        let pages = entry.pages.unwrap();
        assert!(!pages[5].children.is_empty());
        assert!(pages[6].children.is_empty());
        assert!(!layout.pages.as_ref().unwrap()[6].children.is_empty());
    }

    #[test]
    fn cached_geometry_is_not_live_state_and_image_sync_evicts_it() {
        let (projection, _) = jian_ops_schema::screen_projection::project_screens(&fixture());
        let (mut paint, _) = projection.unwrap();
        let mut layout = paint.clone();
        let mut cache = ScreenCache::new(&mut paint, &mut layout).unwrap();
        let mut scene = cache.scene(|_, _| LayoutScene::default());
        scene.active_page_index = 3;
        cache.focus(&paint, &layout, 1);
        cache.scene(|_, _| LayoutScene::default());
        cache.focus(&paint, &layout, 0);
        let reused = cache.scene(|_, _| panic!("expected cache hit"));
        assert_ne!(scene.active_page_index, reused.active_page_index);
        cache.invalidate_images(&paint, &layout);
        assert!(cache.scenes.is_empty());
        layout.responsive = Some(true);
        assert!(ScreenCache::new(&mut paint, &mut layout).is_none());
    }
}
