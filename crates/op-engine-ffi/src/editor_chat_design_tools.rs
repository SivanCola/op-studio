//! Mobile design tool surface: the shared desktop toolset
//! (`op_chat_agent::design_agent_tools`) minus the host arms a phone does
//! not have, plus the transcript tool-card result attachment.

use op_ai::chat_provider::{ChatToolDef, ChatToolResult};
use op_editor_core::ChatState;

/// Desktop design tools whose host arms are unavailable on mobile:
/// `get_screenshot` / `export_nodes` need the render/export registrar the
/// daemon installs, and `spawn_agents` needs the desktop sub-agent session
/// host. Everything else — `batch_design` (script mode included), reads,
/// variables, `ToolSearch` — is the shared implementation.
const MOBILE_UNAVAILABLE_TOOLS: &[&str] = &[
    "get_screenshot",
    "get_motion_frames",
    "export_nodes",
    "spawn_agents",
];

/// Tool definitions the mobile design loop advertises — the shared defs
/// filtered to what this host can execute. Installing the matching
/// `ToolSearch` catalog here (rather than at some startup site) keeps the
/// two views of "what exists on this host" in one place.
pub(crate) fn mobile_design_tool_defs() -> Vec<ChatToolDef> {
    op_chat_agent::design_agent_tools::install_host_tool_catalog(mobile_tool_catalog);
    mobile_tools().collect()
}

fn mobile_tools() -> impl Iterator<Item = ChatToolDef> {
    op_chat_agent::design_agent_tools::design_tool_defs()
        .into_iter()
        .filter(|def| !MOBILE_UNAVAILABLE_TOOLS.contains(&def.name.as_str()))
}

/// Discovery repeats information already sent in the full tool definitions.
/// Drop only prose annotations, retaining constraints and all parameter names
/// (including a parameter literally named "description").
fn strip_parameter_help(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(obj) => {
            if obj
                .get("description")
                .is_some_and(serde_json::Value::is_string)
            {
                obj.remove("description");
            }
            for child in obj.values_mut() {
                strip_parameter_help(child);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                strip_parameter_help(item);
            }
        }
        _ => {}
    }
}

/// `update_3d_scene` arguments that take the same fields as part of a
/// `create_3d_scene` argument, and the wording that replaces them in
/// discovery. Together they would fill half of its budget twice.
const SHARED_3D_ARGUMENTS: [(&str, &str); 2] = [
    ("part", "Fields of a create_3d_scene scene.parts item."),
    ("rig", "Same as create_3d_scene scene.rig."),
];

fn refer_to_create_3d_scene(schema: &mut serde_json::Value) {
    for (argument, wording) in SHARED_3D_ARGUMENTS {
        if let Some(slot) = schema.pointer_mut(&format!("/properties/{argument}")) {
            *slot = serde_json::json!({"type": "object", "description": wording});
        }
    }
}

fn search_descriptor(tool: ChatToolDef) -> String {
    let mut schema: serde_json::Value = serde_json::from_str(&tool.input_schema_json)
        .expect("design tool schemas are validated JSON");
    strip_parameter_help(&mut schema);
    if tool.name == "update_3d_scene" {
        refer_to_create_3d_scene(&mut schema);
    }
    let summary = match tool.name.as_str() {
        // Keep discovery compact, preserving the complete parameter schemas.
        "get_editor_state" => "Page, selection",
        "get_guidelines" => "Task/style guide",
        "get_style_guide_tags" => "Style tags",
        "get_style_guide" => "Style lookup",
        "get_variables" => "Tokens, themes",
        "set_variables" => "Set tokens",
        "apply_design_system" => "Design preset",
        "batch_get" => "Query nodes",
        "snapshot_layout" => "Bounds, overlaps",
        "find_empty_space" => "Free space",
        "batch_design" => "JS or node edits",
        "annotate_image" => "Mark image bounds",
        "get_motion" => "Node motion",
        "apply_motion_preset" => "Motion preset",
        "cad_inspect" => "Geometry in mm",
        "cad_edit" => "Draw/edit in mm",
        "cad_delete" => "Erase by ID",
        "create_3d_scene" => "New 3D layer",
        "get_3d_scene" => "Parts or recipe",
        "update_3d_scene" => "Parts, camera",
        "ToolSearch" => "Name lookup",
        _ => tool
            .description
            .split_inclusive(". ")
            .next()
            .unwrap_or_default()
            .trim_end(),
    };
    // Keep name first for the streaming field extractor used by ToolSearch.
    let name = serde_json::Value::String(tool.name);
    let description = serde_json::Value::String(summary.to_owned());
    format!(r#"{{"name":{name},"description":{description},"inputSchema":{schema}}}"#)
}

/// Search only tools the mobile host can execute. A select query can return
/// every matching descriptor at once, so keep its catalog compact. The
/// advertised definitions and desktop MCP catalog retain their full help.
fn mobile_tool_catalog() -> &'static [&'static str] {
    static ENTRIES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    static CATALOG: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    CATALOG.get_or_init(|| {
        ENTRIES
            .get_or_init(|| mobile_tools().map(search_descriptor).collect())
            .iter()
            .map(String::as_str)
            .collect()
    })
}

/// Record an executed tool call's result on its transcript card — ported
/// from `op-host-desktop::chat_session::attach_tool_result_to_transcript`
/// (single-agent form: mobile runs no sub-agents).
pub(crate) fn attach_tool_result_to_transcript(
    chat: &mut ChatState,
    name: &str,
    result: &ChatToolResult,
) -> bool {
    let Some(index) = chat
        .messages
        .iter()
        .rposition(|message| message.role == op_editor_core::ChatRole::Assistant)
    else {
        return false;
    };
    let msg = &mut chat.messages[index];
    for call in msg.tool_calls.iter_mut().rev() {
        if call.name != name {
            continue;
        }
        let Ok(mut envelope) = serde_json::from_str::<serde_json::Value>(&call.args) else {
            continue;
        };
        let Some(obj) = envelope.as_object_mut() else {
            continue;
        };
        if obj.get("status").and_then(serde_json::Value::as_str) != Some("running") {
            continue;
        }
        let result_value = serde_json::from_str::<serde_json::Value>(&result.content)
            .unwrap_or_else(|_| serde_json::Value::String(result.content.clone()));
        obj.insert("result".into(), result_value);
        let status = if result.is_error { "error" } else { "done" };
        obj.insert(
            "status".into(),
            serde_json::Value::String(status.to_string()),
        );
        call.args = envelope.to_string();
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_preserves_every_parameter_and_constraint_including_3d_surfaces() {
        let catalog = mobile_tool_catalog();
        for tool in mobile_tools() {
            let entry: serde_json::Value = catalog
                .iter()
                .map(|raw| serde_json::from_str::<serde_json::Value>(raw).unwrap())
                .find(|v| v["name"] == tool.name)
                .expect("advertised tool missing from discovery");
            assert!(!entry["description"].as_str().unwrap().is_empty());
            let mut expected: serde_json::Value =
                serde_json::from_str(&tool.input_schema_json).unwrap();
            strip_parameter_help(&mut expected);
            if tool.name == "update_3d_scene" {
                refer_to_create_3d_scene(&mut expected);
            }
            assert_eq!(entry["inputSchema"], expected, "{}", tool.name);
            if tool.name == "create_3d_scene" {
                let parts = &entry["inputSchema"]["properties"]["scene"]["properties"]["parts"];
                assert_eq!(parts["maxItems"], 256);
                assert!(parts["items"]["properties"]["surface"]["oneOf"].is_array());
            }
        }
    }

    #[test]
    fn arguments_discovery_refers_to_really_are_the_same() {
        let schema = |name: &str| -> serde_json::Value {
            let tool = mobile_tools().find(|tool| tool.name == name).unwrap();
            let mut schema = serde_json::from_str(&tool.input_schema_json).unwrap();
            strip_parameter_help(&mut schema);
            schema
        };
        let (create, update) = (schema("create_3d_scene"), schema("update_3d_scene"));
        let scene = &create["properties"]["scene"]["properties"];
        let (item, part) = (&scene["parts"]["items"], &update["properties"]["part"]);
        assert!(item["properties"].is_object());
        assert_eq!(part["properties"], item["properties"]);
        assert!(scene["rig"]["properties"].is_object());
        assert_eq!(update["properties"]["rig"], scene["rig"]);
    }

    #[test]
    fn mobile_defs_are_the_shared_set_minus_host_arms() {
        let defs = mobile_design_tool_defs();
        let names: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
        for unavailable in MOBILE_UNAVAILABLE_TOOLS {
            assert!(
                !names.contains(unavailable),
                "{unavailable} must be filtered"
            );
        }
        for required in [
            "get_editor_state",
            "get_guidelines",
            "get_style_guide",
            "batch_design",
            "snapshot_layout",
            "cad_inspect",
            "cad_edit",
            "cad_delete",
            "ToolSearch",
        ] {
            assert!(names.contains(&required), "{required} must be advertised");
        }
        // ToolSearch must answer from THIS host's tools only: a `select:`
        // query returns every match regardless of `max_results`, and the
        // protocol's Step 2 select list names get_screenshot / spawn_agents.
        let catalog = mobile_tool_catalog();
        assert_eq!(
            catalog.len(),
            names.len(),
            "the ToolSearch catalog must mirror the advertised set"
        );
        for unavailable in MOBILE_UNAVAILABLE_TOOLS {
            assert!(
                !catalog
                    .iter()
                    .any(|entry| entry.contains(&format!("\"name\":\"{unavailable}\""))),
                "{unavailable} must not be discoverable through ToolSearch"
            );
        }
        assert!(
            catalog
                .iter()
                .any(|entry| entry.contains("\"name\":\"batch_design\"")),
            "the build tool must stay discoverable"
        );
        // Guard the context-pressure regression this scoping exists for: the
        // full MCP catalog is ~60 KiB, far past what a weak/flash model
        // should absorb from one `select:` answer.
        let catalog_bytes: usize = catalog.iter().map(|entry| entry.len()).sum();
        assert!(
            catalog_bytes < 12_000,
            "ToolSearch payload grew to {catalog_bytes} bytes"
        );

        // Script mode is live on mobile (rquickjs builds via bindgen), so the
        // advertised batch_design schema must carry the script arm — byte-
        // equal to the MCP catalog the desktop advertises.
        let batch = defs.iter().find(|d| d.name == "batch_design").unwrap();
        assert!(batch.input_schema_json.contains("\"script\""));
    }
}
