use crate::page_groups::{Entry, PageLayout, Slot};
use jian_core::text_input::TextInputState;
use std::collections::HashSet;

#[derive(Clone, Debug, Default)]
pub struct PageNavigation {
    pub collapsed: HashSet<String>,
    pub dialog: Option<Box<PageDialog>>,
    pub drag: Option<PageDrag>,
    pub focused_group: Option<String>,
    pub hovered_group: Option<String>,
    pub show_group_warning: bool,
    pub emphasis: Option<(String, u64)>,
    pub preferred: Option<HashSet<String>>,
    pub source_path: Option<std::path::PathBuf>,
    pub reveal: Option<Entry>,
    pub preferences_dirty: bool,
    pub preferences_loaded: bool,
    pub preferences_key: Option<u64>,
}
#[derive(Clone, Debug)]
pub struct PageDrag {
    pub entry: Entry,
    pub layout: PageLayout,
    pub start: [f32; 2],
    pub current: [f32; 2],
    pub active: bool,
    pub viewport: [f32; 3],
    pub scroll_delta: f32,
    pub dest: Option<(Slot, f32, bool)>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Panel {
    Menu(Option<Entry>),
    Create,
    Append(String),
    Rename(String),
    Transfer(usize),
    Delete(String),
    /// Name a recording: its node and track ids.
    RenameAudio(String, String),
    /// Replace a style everywhere the selection uses it.
    ReplaceStyles,
}
#[derive(Clone, Debug)]
pub struct PageDialog {
    pub panel: Panel,
    pub layout: PageLayout,
    pub anchor: [f32; 2],
    pub input: TextInputState,
    pub filter: TextInputState,
    pub filtering: bool,
    pub selecting: bool,
    pub pointer: Option<[f32; 2]>,
    pub before_preedit: Option<TextInputState>,
    pub checked: HashSet<usize>,
    /// What `Panel::ReplaceStyles` lists; `checked` holds the picked one.
    pub styles: Vec<crate::StyleUse>,
    pub top: usize,
    pub cursor: usize,
    pub confirm: bool,
    pub keyboard_rows: bool,
    pub filtered: std::sync::OnceLock<Vec<usize>>,
    pub transfer_origin: Option<(String, usize)>,
    pub inline: Option<[f32; 3]>,
}
impl PageNavigation {
    pub fn remember(&mut self) {
        self.preferred = Some(self.collapsed.clone());
        self.preferences_dirty = true;
    }
}
impl crate::EditorState {
    pub fn sync_group_preferences(
        &mut self,
        key: u64,
        load: impl FnOnce() -> Option<String>,
        save: impl FnOnce(&str),
    ) {
        if self.page_groups.is_empty() || self.find.is_some() {
            return;
        }
        let nav = &mut self.page_nav;
        if nav.preferences_key != Some(key) {
            if nav.preferences_loaded {
                nav.preferences_dirty = true;
            }
            nav.preferences_key = Some(key);
        }
        if !nav.preferences_loaded && !nav.preferences_dirty {
            let stored: HashSet<String> = load()
                .and_then(|source| serde_json::from_str(&source).ok())
                .unwrap_or_default();
            nav.collapsed = self
                .page_groups
                .iter()
                .filter(|group| stored.contains(&group.id))
                .map(|group| group.id.clone())
                .collect();
        }
        if nav.preferred.is_none() {
            nav.preferred = Some(nav.collapsed.clone());
        }
        nav.preferences_loaded = true;
        if std::mem::take(&mut nav.preferences_dirty) {
            let ids: Vec<_> = self
                .page_groups
                .iter()
                .map(|group| &group.id)
                .filter(|id| nav.preferred.as_ref().is_some_and(|set| set.contains(*id)))
                .collect();
            if let Ok(json) = serde_json::to_string(&ids) {
                save(&json);
            }
        }
    }
}
impl PageDialog {
    pub fn active_field(&self) -> Option<&TextInputState> {
        match self.panel {
            Panel::Create | Panel::Transfer(_) | Panel::ReplaceStyles if self.filtering => {
                Some(&self.filter)
            }
            Panel::Append(_) => Some(&self.filter),
            Panel::Create | Panel::Rename(_) | Panel::RenameAudio(..) | Panel::ReplaceStyles => {
                Some(&self.input)
            }
            _ => None,
        }
    }
    /// Whether the dialog lists rows to pick from under a filter.
    pub fn picks_rows(&self) -> bool {
        matches!(
            self.panel,
            Panel::Create | Panel::Append(_) | Panel::ReplaceStyles
        )
    }
    pub fn cancel_preedit(&mut self) {
        if let Some(previous) = self.before_preedit.take() {
            *self.field() = previous;
        }
    }
    pub fn preedit(&mut self, text: &str, cursor: usize, now_ms: u64) {
        if text.is_empty() {
            self.cancel_preedit();
        } else if let Some(input) = self.active_field() {
            if self.before_preedit.is_none() {
                self.before_preedit = Some(input.clone());
            }
            self.selecting = false;
            self.field().set_composition(text, cursor, now_ms);
        }
    }
    pub fn field(&mut self) -> &mut TextInputState {
        self.filtered.take();
        if self.filtering {
            &mut self.filter
        } else {
            &mut self.input
        }
    }
}
