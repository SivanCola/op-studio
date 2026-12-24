//! In-memory, file-free 3D creation shared by chat and the full MCP catalog.
use crate::{McpTool, ToolErrorCode, ToolOutcome};
use op_editor_core::{
    model3d::{Model3d, Part, Solid, MAX_PARTS, MAX_SCENE_BYTES},
    walkers, EditorCommand, EditorState, NodeId,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const NAMES: [&str; 3] = ["create_3d_scene", "get_3d_scene", "update_3d_scene"];
pub struct SceneTool {
    name: &'static str,
    state: EditorState,
}
pub fn snapshot(state: &EditorState, name: &str) -> Option<SceneTool> {
    NAMES
        .into_iter()
        .find(|&s| s == name)
        .map(|name| SceneTool {
            name,
            state: state.clone(),
        })
}
type Args = BTreeMap<String, String>;
impl McpTool for SceneTool {
    fn name(&self) -> &str {
        self.name
    }
    fn call(&self, args: &Args) -> ToolOutcome {
        self.run(args)
            .unwrap_or_else(|err| ToolOutcome::Err(ToolErrorCode::InvalidArgument, err))
    }
}

// Presets authored via tools should match the inspector. Do this only on
// creation or an explicit finish change, never while reopening a document.
fn seed_finish(data: &mut Value) -> Result<(), String> {
    let Some(value) = data.get("finish") else {
        return Ok(());
    };
    let finish = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
    let mut preset = Part::new(String::new(), Solid::Box);
    preset.apply_finish(finish);
    for (name, value) in [
        ("roughness", preset.roughness),
        ("metallic", preset.metallic),
        ("tile_size", preset.tile_size),
        ("bump", preset.bump),
        ("specular", preset.specular),
        ("clearcoat", preset.clearcoat),
        ("coat_roughness", preset.coat_roughness),
        ("sheen", preset.sheen),
        ("sheen_roughness", preset.sheen_roughness),
        ("anisotropy", preset.anisotropy),
    ] {
        if data.get(name).is_none() {
            data[name] = json!(value);
        }
    }
    Ok(())
}

fn authored(raw: &str) -> Result<Model3d, String> {
    if !raw.contains("\"finish\"") {
        return Model3d::parse(raw);
    }
    if raw.len() > MAX_SCENE_BYTES {
        return Err("3D scene exceeds 32 MiB".into());
    }
    let mut input: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    if let Some(parts) = input.get_mut("parts").and_then(Value::as_array_mut) {
        if parts.len() > MAX_PARTS {
            return Err("too many parts".into());
        }
        for part in parts {
            seed_finish(part)?;
        }
    }
    let model: Model3d = serde_json::from_value(input).map_err(|e| e.to_string())?;
    model.validate()?;
    Ok(model)
}

fn patch(spec: &mut Model3d, args: &Args) -> Result<(), String> {
    let mut changed = false;
    if let Some(raw) = args.get("rig") {
        if spec.parts.iter().any(|p| p.locked && p.skin.is_some()) {
            return Err("unlock skinned parts before replacing the skeleton".into());
        }
        spec.rig = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        if spec.rig.is_none() {
            for part in &mut spec.parts {
                part.skin = None;
            }
        }
        changed = true;
    }
    if let Some(raw) = args.get("view") {
        let input: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let mut scene = json!(spec);
        for (key, v) in input.as_object().ok_or("view must be an object")? {
            if !matches!(
                key.as_str(),
                "yaw"
                    | "pitch"
                    | "light"
                    | "zoom"
                    | "spin"
                    | "shadows"
                    | "softbox"
                    | "fov"
                    | "orthographic_height"
                    | "camera_target"
                    | "fill_light"
            ) {
                return Err(format!("unknown camera property {key}"));
            }
            scene[key] = v.clone();
        }
        *spec = serde_json::from_value(scene).map_err(|e| e.to_string())?;
        changed = true;
    }
    if args.contains_key("part") && args.contains_key("removePart") {
        return Err("choose part or removePart".into());
    }
    if let Some(id) = args.get("removePart") {
        if spec.parts.len() == 1 {
            return Err("cannot remove the last part".into());
        }
        let i = spec
            .parts
            .iter()
            .position(|p| p.id == *id)
            .ok_or("unknown part")?;
        if spec.parts[i].locked {
            return Err("unlock this part first".into());
        }
        spec.parts.remove(i);
        if spec.active > i {
            spec.active -= 1;
        }
        spec.active = spec.active.min(spec.parts.len() - 1);
        changed = true;
    }
    if let Some(raw) = args.get("part") {
        let mut data: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let key = data
            .get("id")
            .and_then(Value::as_str)
            .ok_or("part.id required")?;
        if let Some(index) = spec.parts.iter().position(|p| p.id == key) {
            if spec.parts[index].locked
                && data.as_object().is_some_and(|obj| {
                    obj.keys()
                        .any(|s| !matches!(s.as_str(), "id" | "locked" | "hidden"))
                })
            {
                return Err("unlock this part first".into());
            }
            let mut original = json!(spec.parts[index]);
            if data.get("finish").is_some_and(|v| *v != original["finish"]) {
                seed_finish(&mut data)?;
            }
            if data.get("kind").is_some() {
                original["surface"] = Value::Null;
            }
            for (k, v) in data.as_object().ok_or("part must be an object")? {
                original[k] = v.clone();
            }
            spec.parts[index] = serde_json::from_value(original).map_err(|e| e.to_string())?;
            spec.active = index;
        } else {
            if spec.parts.len() >= MAX_PARTS {
                return Err("too many parts".into());
            }
            seed_finish(&mut data)?;
            let new: Part = serde_json::from_value(data).map_err(|e| e.to_string())?;
            spec.active = spec.parts.len();
            spec.parts.push(new);
        }
        changed = true;
    }
    if !changed {
        return Err("provide rig, view, part or removePart".into());
    }
    spec.validate()
}
impl SceneTool {
    fn run(&self, args: &Args) -> Result<ToolOutcome, String> {
        if self.name == "create_3d_scene" {
            let spec = authored(args.get("scene").map_or("{}", String::as_str))?;
            let field = |name: &str, default: i32| {
                args.get(name).map_or(Ok(default), |s| {
                    s.parse::<i32>().map_err(|_| format!("invalid {name}"))
                })
            };
            let bounds = [
                field("x", 0)?,
                field("y", 0)?,
                field("width", 300)?,
                field("height", 300)?,
            ];
            let name = args.get("name").map_or("3D", String::as_str);
            let (id, node) = self.state.model_3d_node(&spec, name, bounds)?;
            let parent_id = args
                .get("parentId")
                .and_then(|s| NodeId::new_opt(s.trim()))
                .unwrap_or(NodeId::NONE);
            if parent_id.is_real() && !self.state.is_editable(&parent_id) {
                return Err("invalid or locked parent".into());
            }
            let command = EditorCommand::InsertAuthoredSubtreePreservingRoots {
                nodes: vec![node],
                parent_id,
                page_id: None,
            };
            return Ok(ToolOutcome::OkJsonWithCommand(
                json!({"nodeId":id.as_str(),"partCount":spec.parts.len()}).to_string(),
                command,
            ));
        }
        let id = args
            .get("nodeId")
            .and_then(|s| NodeId::new_opt(s.trim()))
            .ok_or("nodeId required")?;
        let mut spec = walkers::find_node(self.state.active_children(), &id)
            .and_then(Model3d::read)
            .ok_or("3D layer not found on active page")?;
        if self.name == "get_3d_scene" {
            let mut summary = json!(spec);
            for (row, part) in summary["parts"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .zip(&spec.parts)
            {
                if let Some(surface) = &part.surface {
                    row.as_object_mut().unwrap().remove("surface");
                    row["triangles"] = json!(surface.mesh.indices().len() / 3);
                    if args.get("partId") == Some(&part.id) {
                        row["surface"] = surface.recipe().unwrap_or(Value::Null);
                    }
                }
            }
            if let Some(part) = args.get("partId") {
                let found = summary["parts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|p| p["id"].as_str() == Some(part.as_str()))
                    .ok_or("part not found")?;
                return Ok(ToolOutcome::OkJson(
                    json!({"nodeId":id.as_str(),"part":found}).to_string(),
                ));
            }
            return Ok(ToolOutcome::OkJson(
                json!({"nodeId":id.as_str(),"scene":summary}).to_string(),
            ));
        }
        let before = spec.clone();
        patch(&mut spec, args)?;
        if spec == before {
            return Ok(ToolOutcome::OkJson(
                json!({"nodeId":id.as_str(),"changed":false}).to_string(),
            ));
        }
        let reply = json!({"nodeId":id.as_str(),"changed":true,"partCount":spec.parts.len(),"active":spec.parts[spec.active].id});
        Ok(ToolOutcome::OkJsonWithCommand(
            reply.to_string(),
            self.state.patch_model_3d_command(id, &spec)?,
        ))
    }
}

#[cfg(test)]
mod rig_tests {
    use super::*;
    #[test]
    fn model3d_mcp_attach_and_reject_invalid_rig() {
        let mut m = Model3d::default();
        let skeleton = json!({"bones":[{"name":"root","pivot":[0,0,0]}],
        "clips":[{"name":"still","duration":1.0,"tracks":[{"bone":0,"keys":[{"time":0}]}]}]});
        let args = Args::from([
            ("rig".to_string(), skeleton.to_string()),
            (
                "part".to_string(),
                json!({"id":"Box 1","skin":{"bone":0}}).to_string(),
            ),
        ]);
        patch(&mut m, &args).unwrap();
        assert_eq!(m.parts[0].skin.as_ref().unwrap().bone, 0);
        let encoded = m.encode().unwrap();
        m.parts[0].locked = true;
        assert!(patch(&mut m, &args).is_err());
        let mut next = Model3d::parse(&encoded[6..]).unwrap();
        assert!(patch(
            &mut next,
            &Args::from([(
                "part".into(),
                json!({"id":"Box 1","skin":{"bone":3}}).to_string()
            )])
        )
        .is_err());
    }
}
