//! Typed JSON transport for the same native stage tools used by the editor.
use crate::command_mappers::{parse_json_object, resolve_arg};
use crate::{CliError, Command, Flags};
use serde_json::{json, Value};

const USAGE: &str = "Usage: op 3d create [<json|@file|->] | get <nodeId> [--part ID] | update <nodeId> <json|@file|-> | export <nodeId> --output MODEL.glb";

pub(crate) fn map(args: &[String], flags: &Flags) -> Result<Command, CliError> {
    let mut a = args.iter().map(String::as_str);
    let action = a.next().ok_or_else(|| CliError::usage(USAGE))?;
    let flag = |name: &str| -> Result<Option<&str>, CliError> {
        match flags.get(name) {
            Some(Some(value)) if !value.trim().is_empty() => Ok(Some(value)),
            Some(_) => Err(CliError::Usage(format!("--{name} needs a value"))),
            None => Ok(None),
        }
    };
    for name in flags.keys() {
        if !matches!(
            (action, name.as_str()),
            ("get", "part") | ("export", "output")
        ) {
            return Err(CliError::Usage(format!(
                "unexpected --{name} for 3d {action}"
            )));
        }
    }
    let node = |id: Option<&str>| {
        id.filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .ok_or_else(|| CliError::usage(USAGE))
    };
    let (tool, body) = match (action, a.len()) {
        ("create", 0) => ("create_3d_scene", json!({})),
        ("create", 1) => {
            let mut data = parse_json_object(&resolve_arg(a.next())?)?;
            // A plain scene and the full create_3d_scene envelope are both useful.
            if data.get("parts").is_some() {
                data = json!({"scene":data});
            }
            fields(
                &data,
                &["scene", "name", "parentId", "x", "y", "width", "height"],
            )?;
            if data.get("scene").is_some_and(|s| !s.is_object()) {
                return Err(CliError::usage("scene must be a JSON object"));
            }
            ("create_3d_scene", data)
        }
        ("get", 1) => {
            let mut data = json!({"nodeId":node(a.next())?});
            if let Some(part) = flag("part")? {
                data["partId"] = json!(part);
            }
            ("get_3d_scene", data)
        }
        ("update", 2) => {
            let id = node(a.next())?;
            let mut data = parse_json_object(&resolve_arg(a.next())?)?;
            fields(&data, &["nodeId", "view", "part", "removePart", "rig"])?;
            if data
                .get("nodeId")
                .is_some_and(|v| v.as_str() != Some(id.as_str()))
            {
                return Err(CliError::usage("nodeId conflicts with command target"));
            }
            if !["view", "part", "removePart", "rig"]
                .iter()
                .any(|k| data.get(k).is_some())
            {
                return Err(CliError::usage("expected part, removePart, rig or view"));
            }
            data["nodeId"] = Value::String(id);
            ("update_3d_scene", data)
        }
        ("export", 1) => {
            let mut export = flags.clone();
            flag("output")?.ok_or_else(|| CliError::usage("--output is required"))?;
            export.insert("item".into(), Some(node(a.next())?));
            export.insert("format".into(), Some("glb".into()));
            return crate::export_cli::map_export(&export);
        }
        _ => return Err(CliError::usage(USAGE)),
    };
    Ok(Command::ToolCallJson {
        tool: tool.into(),
        args_json: body.to_string(),
    })
}

fn fields(data: &Value, allowed: &[&str]) -> Result<(), CliError> {
    for name in data.as_object().expect("parsed JSON object").keys() {
        if !allowed.contains(&name.as_str()) {
            return Err(CliError::Usage(format!(
                "unexpected field {name:?}, expected {}",
                allowed.join(", ")
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &[&str]) -> Result<Command, CliError> {
        crate::parse_args(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
            .map(|v| v.command)
    }
    fn request(args: &[&str], expected: &str) -> Value {
        let Command::ToolCallJson { tool, args_json } = parse(args).unwrap() else {
            panic!("typed call expected")
        };
        assert_eq!(tool, expected);
        serde_json::from_str(&args_json).unwrap()
    }
    #[test]
    fn structured_json_round_trips() {
        let s = r#"{"parts":[{"id":"边框","kind":"torus"}],"spin":false}"#;
        let bare = request(&["3d", "create", s], "create_3d_scene");
        let full = request(
            &["3d", "create", &format!(r#"{{"scene":{s},"width":420}}"#)],
            "create_3d_scene",
        );
        assert_eq!(bare["scene"], full["scene"]);
        assert_eq!(bare["scene"]["spin"], false);
        assert_eq!(full["width"], 420);
        assert_eq!(
            request(&["3d", "get", "n1", "--part", "边框"], "get_3d_scene"),
            json!({"nodeId":"n1","partId":"边框"})
        );
        let patch = request(
            &[
                "3d",
                "update",
                "n1",
                r#"{"part":{"id":"框","hidden":true},"view":{"yaw":-65}}"#,
            ],
            "update_3d_scene",
        );
        assert_eq!(patch["part"]["hidden"], true);
        assert_eq!(patch["view"]["yaw"], -65);
        assert_eq!(patch["nodeId"], "n1");
        assert_eq!(
            parse(&["3d", "export", "n1", "--output", "a.glb"]).unwrap(),
            parse(&["export", "--item", "n1", "--output", "a.glb", "--format", "glb"]).unwrap()
        );
    }
    #[test]
    fn reject_ambiguous_targets_and_bad_input() {
        for a in [
            &["3d", "create", "[]"][..],
            &["3d", "create", r#"{"scen":{}}"#],
            &["3d", "get", "n", "--part"],
            &["3d", "update", "n", r#"{"nodeId":"m","view":{}}"#],
            &["3d", "export", "n"],
            &["3d", "create", "--file", "wrong.op"],
        ] {
            assert!(parse(a).is_err(), "{a:?}");
        }
    }
}
