//! Share the embedded modeling guide across MCP, tool turns and skill export.
use crate::{get_skill_by_name, resolver::match_trigger, DesignVerifyProtocol};
pub const IMAGE_TO_3D: &str = "image-to-3d";

/// Keep the trigger in one place, including hosts which do not run the
/// general generation skill resolver before choosing a tool loop.
pub fn modeling_skill(message: &str) -> Option<&'static str> {
    let skill = get_skill_by_name(IMAGE_TO_3D)?;
    let text = message.to_lowercase();
    let reference = [
        "图",
        "照片",
        "视角",
        "造型",
        "模型",
        "3d",
        "三维",
        "op studio",
    ]
    .iter()
    .any(|s| text.contains(s));
    let explicit = text.contains(IMAGE_TO_3D) || text.contains("3d_scene");
    if !explicit
        && [
            "3d model viewer ui",
            "3d modeling app ui",
            "3d 模型展示网页",
            "3d 模型展示页面",
            "数据建模",
            "数据库建模",
            "数学建模",
        ]
        .iter()
        .any(|s| text.contains(s))
    {
        return None;
    }
    let named = match_trigger(&skill.meta.trigger, message, &Default::default());
    (named || reference && text.contains("建模")).then_some(skill.content.trim())
}

pub(super) fn modeling_prompt(guide: &str, verify: DesignVerifyProtocol) -> String {
    let review=match verify {
        DesignVerifyProtocol::Screenshot=>"Use get_screenshot with nodeId for visual checks. Read the result, patch the same layer and recheck before finishing.",
        DesignVerifyProtocol::LayoutSnapshot=>"This host supports structural verification only. Use snapshot_layout and get_3d_scene. Skip rendering and file export if unavailable.",
    };
    let mut prompt=format!("You are the OP Studio 3D modeling agent. Work on the user's active page. Use only tools exposed by this host. Answer informational requests without writes. Inspect get_editor_state first when editing. For an editable model, create or patch the 3D layer directly. Do not scaffold a mobile screen or a marketing page.\n\n{guide}\n\n{review}");
    crate::append_image_self_check_scope(&mut prompt);
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{design_agent_system_prompt_with_skills_for as prompt, guideline_for};
    #[test]
    fn modeling_intent_and_host_verification() {
        for text in [
            "把这张照片做成 3D 模型",
            "四视图建模",
            "参考这张图在 OP Studio 里面建模",
            "Build a 3D model from this photo",
            "image-to-3D",
        ] {
            let skill = modeling_skill(text).unwrap();
            assert_eq!(guideline_for(IMAGE_TO_3D).unwrap(), skill);
            let desktop = prompt(text, DesignVerifyProtocol::Screenshot);
            assert!(desktop.contains("get_screenshot"));
            assert_eq!(desktop.matches(skill).count(), 1);
            let phone = prompt(text, DesignVerifyProtocol::LayoutSnapshot);
            assert!(phone.contains("snapshot_layout") && !phone.contains("get_screenshot"));
        }
        for text in [
            "设计一个 3D 风格的网页",
            "3D typography for a poster",
            "database modeling",
            "Design a 3D model viewer UI",
            "按图做数据建模",
            "把截图转成登录页面",
        ] {
            assert!(modeling_skill(text).is_none());
        }
    }
    #[test]
    fn example_is_a_create_envelope() {
        let guide = guideline_for(IMAGE_TO_3D).unwrap();
        let raw = guide
            .split_once("```json\n")
            .unwrap()
            .1
            .split_once("\n```")
            .unwrap()
            .0;
        let object: serde_json::Value = serde_json::from_str(raw).unwrap();
        assert_eq!(object["scene"]["parts"].as_array().unwrap().len(), 2);
    }
}
