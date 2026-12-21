use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Finish {
    #[default]
    Plain,
    Stone,
    Gold,
    Iron,
    Timber,
    Glaze,
    Snow,
    Silk,
    Fur,
    Satin,
    Pearl,
    Lace,
}
impl Finish {
    pub const ALL: [Self; 12] = [
        Self::Plain,
        Self::Stone,
        Self::Gold,
        Self::Iron,
        Self::Timber,
        Self::Glaze,
        Self::Snow,
        Self::Silk,
        Self::Fur,
        Self::Satin,
        Self::Pearl,
        Self::Lace,
    ];
    pub fn label(self, zh: bool) -> &'static str {
        let pair = [
            ("Plain", "纯色"),
            ("Stone", "石材"),
            ("Gold", "鎏金"),
            ("Iron", "玄铁"),
            ("Timber", "木纹"),
            ("Glaze", "釉面"),
            ("Snow", "积雪"),
            ("Silk", "丝绸"),
            ("Fur", "绒毛"),
            ("Satin", "绸缎"),
            ("Pearl", "珍珠"),
            ("Lace", "蕾丝"),
        ][self as usize];
        if zh {
            pair.1
        } else {
            pair.0
        }
    }
    pub fn preset(self) -> [f32; 4] {
        match self {
            Self::Plain => [0., 0.72, 0., 12.],
            Self::Stone => [0., 0.87, 1.2, 11.],
            Self::Gold => [0.86, 0.28, 0.48, 5.],
            Self::Iron => [0.72, 0.38, 0.83, 7.],
            Self::Timber => [0., 0.58, 0.7, 14.],
            Self::Glaze => [0.08, 0.24, 0.48, 7.],
            Self::Snow => [0., 0.84, 0.62, 12.],
            Self::Fur => [0., 0.83, 1., 8.],
            Self::Satin => [0.12, 0.235, 0.28, 13.],
            Self::Pearl => [0.15, 0.18, 0.05, 12.],
            Self::Lace => [0., 0.61, 0.67, 6.],
            Self::Silk => [0., 0.49, 0.28, 4.],
        }
    }
}
