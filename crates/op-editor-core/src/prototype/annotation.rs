use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AnnotationDetails {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub element: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_width: Option<f32>,
}

impl AnnotationDetails {
    pub const MIN_WIDTH: f32 = 120.;
    pub const MAX_WIDTH: f32 = 480.;
    pub fn valid(&self) -> bool {
        self.max_width
            .is_none_or(|width| (Self::MIN_WIDTH..=Self::MAX_WIDTH).contains(&width))
    }
}

pub struct AnnotationEdit<'a> {
    pub style: FlowStyle,
    pub label: Option<&'a str>,
    pub routing: Option<Routing>,
    pub details: AnnotationDetails,
}

impl EditorState {
    pub fn begin_note_edit(&mut self, id: NodeId) -> bool {
        use jian_core::text_input::TextInputState;
        let links = self.prototype_links();
        let Some(description) = links.iter().find_map(|link| match &link.kind {
            LinkKind::Annotation {
                id: key, details, ..
            } if key == &id => Some(&details.description),
            _ => None,
        }) else {
            return false;
        };
        if !self.is_subtree_unlocked(&id) || !self.start_rename_layer(id) {
            return false;
        }
        if let Some(rename) = &mut self.ui.layer_rename {
            rename.note = Some(crate::ui_draft::NoteDraft {
                other: TextInputState::with_text(description.clone()),
                editing_description: false,
            });
            rename.input.select_all();
        }
        true
    }
    pub(crate) fn commit_note_text(&mut self, id: &NodeId, title: &str, description: &str) {
        let links = self.prototype_links();
        let Some(link) = links
            .iter()
            .find(|link| matches!(&link.kind,LinkKind::Annotation{id:key,..} if key==id))
        else {
            return;
        };
        let LinkKind::Annotation { style, details, .. } = &link.kind else {
            return;
        };
        if title.trim().is_empty() {
            return;
        }
        let mut details = details.clone();
        details.description = description.trim().to_owned();
        let edit = AnnotationEdit {
            style: *style,
            label: Some(title),
            routing: None,
            details,
        };
        if let Some((_, command)) =
            self.annotation_edit_command(&link.source, &link.target, Some(link), edit)
        {
            if self.write_link_patch(command) {
                self.editor_ui.prototype.selected = connections(self.active_children())
                    .into_iter()
                    .find(|item| matches!(&item.kind,LinkKind::Annotation{id:key,..} if key==id));
            }
        }
    }

    pub fn add_element_note(&mut self, source: &NodeId, label: &str) -> Option<NodeId> {
        let (id, command) = self.annotation_edit_command(
            source,
            source,
            None,
            AnnotationEdit {
                style: FlowStyle {
                    dashed: true,
                    arrow: false,
                },
                label: Some(label),
                routing: None,
                details: AnnotationDetails {
                    element: true,
                    ..Default::default()
                },
            },
        )?;
        self.apply(command).then_some(id)
    }

    pub fn update_note_details(&mut self, link: &Link, details: AnnotationDetails) -> bool {
        let LinkKind::Annotation { style, .. } = &link.kind else {
            return false;
        };
        let Some((_, command)) = self.annotation_edit_command(
            &link.source,
            &link.target,
            Some(link),
            AnnotationEdit {
                style: *style,
                label: None,
                routing: None,
                details: details.clone(),
            },
        ) else {
            return false;
        };
        if !self.write_link_patch(command) {
            return false;
        }
        let mut updated = link.clone();
        if let LinkKind::Annotation {
            details: current, ..
        } = &mut updated.kind
        {
            *current = details;
        }
        self.editor_ui.prototype.selected = Some(updated);
        true
    }
}
