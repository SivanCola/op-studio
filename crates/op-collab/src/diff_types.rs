use crate::{
    ApplyLimits, CanonicalHash, CanonicalHashError, CollabApplyError, CollabTxn, PageRef,
    PeerNamespace, Role,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffContext {
    pub namespace: PeerNamespace,
    pub role: Role,
    pub next_id_counter: Option<u64>,
    pub limits: ApplyLimits,
    /// Largest transaction the edit may become, as encoded for the wire.
    pub max_txn_bytes: usize,
    /// Whether the owner understands document-level edits.
    pub document_fields: bool,
    /// Whether the owner understands edits to canvas comments.
    pub comments: bool,
}

impl DiffContext {
    pub fn new(namespace: PeerNamespace, role: Role, next_id_counter: Option<u64>) -> Self {
        Self {
            namespace,
            role,
            next_id_counter,
            limits: ApplyLimits::default(),
            max_txn_bytes: crate::MAX_AUTHORED_TXN_BYTES as usize,
            document_fields: false,
            comments: false,
        }
    }

    /// Allow what the owner of `session` accepts.
    pub fn in_session(mut self, session: &crate::SessionId) -> Self {
        self.max_txn_bytes = session.max_authored_txn_bytes();
        self.document_fields = session.accepts_large_edits();
        self.comments = session.accepts_comments();
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SupportedNodeField {
    Name,
    X,
    Y,
    Rotation,
    Opacity,
    Width,
    Height,
    MinWidth,
    MaxWidth,
    MinHeight,
    MaxHeight,
    Layout,
    Gap,
    Padding,
    JustifyContent,
    AlignItems,
    ClipContent,
    CornerRadius,
    Fill,
    Stroke,
    Content,
    X2,
    Y2,
    /// The 3D scene a rectangle carries in `explain`. Other `explain` text is
    /// not synchronised.
    Model3d,
    /// How a node's own property changes ease.
    Transition,
    /// Keyframe animations, as one list.
    Animations,
    /// A container's embedded soundtracks, as one list.
    AudioTracks,
    /// A setting of the document rather than a layer, by its file-format
    /// name; see [`crate::document_field`].
    Document(&'static str),
    /// A setting copied as it is, by its file-format name.
    Plain(&'static str),
}

/// Settings that travel as they are. Interactions, component links and shared
/// variables are absent: their meaning depends on other parts of a document.
const PLAIN_FIELDS: &[&str] = &[
    "role",
    "semantics",
    "constraints",
    "visible",
    "locked",
    "pin",
    "flipX",
    "flipY",
    "mask",
    "maskType",
    "blendMode",
    "theme",
    "effects",
    "stickyChildren",
    "innerRadius",
    "startAngle",
    "sweepAngle",
    "polygonCount",
    "d",
    "anchors",
    "closed",
    "fillRule",
    "iconId",
    "iconFontName",
    "iconFontFamily",
    "fontFamily",
    "fontSize",
    "fontWeight",
    "fontStyle",
    "letterSpacing",
    "lineHeight",
    "textAlign",
    "textAlignVertical",
    "textGrowth",
    "underline",
    "strikethrough",
    "src",
    "objectFit",
    "exposure",
    "contrast",
    "saturation",
    "temperature",
    "tint",
    "highlights",
    "shadows",
    "imagePrompt",
    "imageSearchQuery",
    "placeholder",
    "value",
    "secure",
    "returnKeyHint",
    "leadingIcon",
    "trailingIcon",
    "maxVisibleLines",
    "options",
    "checked",
    "label",
    "min",
    "max",
    "step",
    "indeterminate",
    "tabs",
    "states",
];

impl SupportedNodeField {
    /// Canonical schema field name.
    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::X => "x",
            Self::Y => "y",
            Self::Rotation => "rotation",
            Self::Opacity => "opacity",
            Self::Width => "width",
            Self::Height => "height",
            Self::MinWidth => "minWidth",
            Self::MaxWidth => "maxWidth",
            Self::MinHeight => "minHeight",
            Self::MaxHeight => "maxHeight",
            Self::Layout => "layout",
            Self::Gap => "gap",
            Self::Padding => "padding",
            Self::JustifyContent => "justifyContent",
            Self::AlignItems => "alignItems",
            Self::ClipContent => "clipContent",
            Self::CornerRadius => "cornerRadius",
            Self::Fill => "fill",
            Self::Stroke => "stroke",
            Self::Content => "content",
            Self::X2 => "x2",
            Self::Y2 => "y2",
            Self::Model3d => "explain",
            Self::Transition => "transition",
            Self::Animations => "animations",
            Self::AudioTracks => "audioTracks",
            Self::Document(name) | Self::Plain(name) => name,
        }
    }

    /// Name shown to people in conflict notices.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Model3d => "3D",
            other => other.wire_name(),
        }
    }

    pub(crate) fn from_wire_name(value: &str) -> Option<Self> {
        Some(match value {
            "name" => Self::Name,
            "x" => Self::X,
            "y" => Self::Y,
            "rotation" => Self::Rotation,
            "opacity" => Self::Opacity,
            "width" => Self::Width,
            "height" => Self::Height,
            "minWidth" => Self::MinWidth,
            "maxWidth" => Self::MaxWidth,
            "minHeight" => Self::MinHeight,
            "maxHeight" => Self::MaxHeight,
            "layout" => Self::Layout,
            "gap" => Self::Gap,
            "padding" => Self::Padding,
            "justifyContent" => Self::JustifyContent,
            "alignItems" => Self::AlignItems,
            "clipContent" => Self::ClipContent,
            "cornerRadius" => Self::CornerRadius,
            "fill" => Self::Fill,
            "stroke" => Self::Stroke,
            "content" => Self::Content,
            "x2" => Self::X2,
            "y2" => Self::Y2,
            "explain" => Self::Model3d,
            "transition" => Self::Transition,
            "animations" => Self::Animations,
            "audioTracks" => Self::AudioTracks,
            other => Self::Plain(PLAIN_FIELDS.iter().find(|name| **name == other)?),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Missing,
    Value(serde_json::Value),
}

#[derive(Debug, Clone, PartialEq)]
pub struct NodeFieldChange {
    pub page: PageRef,
    pub node_id: String,
    pub field: SupportedNodeField,
    pub before: FieldValue,
    pub desired: FieldValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructuralMove {
    pub node_id: String,
    pub from_parent: Option<String>,
    pub from_index: u32,
    pub to_parent: Option<String>,
    pub to_index: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StructuralChanges {
    pub inserted_ids: Vec<String>,
    pub deleted_ids: Vec<String>,
    pub moves: Vec<StructuralMove>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EditChanges {
    Property(Vec<NodeFieldChange>),
    Structure(StructuralChanges),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SupportedDiff {
    pub txn: CollabTxn,
    pub changes: EditChanges,
}

#[derive(Debug, thiserror::Error)]
pub enum DiffError {
    #[error("before document is invalid: {0}")]
    InvalidBefore(#[source] CollabApplyError),
    #[error("after document is invalid: {0}")]
    InvalidAfter(#[source] CollabApplyError),
    #[error("documents contain no collaboration-visible change")]
    NoDocumentChange,
    #[error("document field `{field}` is not supported by M1 collaboration")]
    UnsupportedDocumentField { field: String },
    #[error("page structure or metadata is not supported by M1 collaboration")]
    UnsupportedPageChange,
    #[error("node `{node_id}` changed canonical kind from `{before}` to `{after}`")]
    NodeKindChanged {
        node_id: String,
        before: String,
        after: String,
    },
    #[error("node `{node_id}` kind `{kind}` is not supported by the M1 edit matrix")]
    UnsupportedNodeKind { node_id: String, kind: String },
    #[error("node `{node_id}` field `{field}` is not supported by the M1 edit matrix")]
    UnsupportedNodeField { node_id: String, field: String },
    #[error("node `{node_id}` field `{field}` contains an unsupported value")]
    UnsupportedFieldValue { node_id: String, field: String },
    #[error("node `{node_id}` cannot move between collaboration page roots")]
    CrossPageMove { node_id: String },
    #[error("collaboration index does not fit the fixed-width wire representation")]
    IndexOverflow,
    #[error("generated transaction has {actual} operations; limit is {limit}")]
    TooManyOperations { actual: usize, limit: usize },
    #[error("generated transaction is {actual} bytes; limit is {limit}")]
    TransactionTooLarge { actual: usize, limit: usize },
    #[error("generated transaction failed exact replay: {0}")]
    Replay(#[source] CollabApplyError),
    #[error("generated transaction replay hash differs from authored after document")]
    ReplayHashMismatch {
        expected: CanonicalHash,
        actual: CanonicalHash,
    },
    #[error("collaboration diff hashing failed: {0}")]
    CanonicalHash(#[from] CanonicalHashError),
    #[error("collaboration diff serialization failed: {0}")]
    Serialize(#[from] serde_json::Error),
    #[error("internal structural diff could not reproduce the authored document")]
    StructuralPlanningMismatch,
}
