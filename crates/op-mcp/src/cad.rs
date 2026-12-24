//! File-free access to the active page. Writes follow the same allocator,
//! undo, permission and document sync path as the host's other tools.
use crate::{McpTool, ToolErrorCode, ToolOutcome};
use op_editor_core::EditorState;
use std::collections::BTreeMap;

pub const NAMES: [&str; 3] = ["cad_inspect", "cad_edit", "cad_delete"];

pub struct CadTool {
    name: &'static str,
    state: EditorState,
}

pub fn snapshot(state: &EditorState, requested: &str) -> Option<CadTool> {
    let name = NAMES.into_iter().find(|&s| s == requested)?;
    Some(CadTool {
        name,
        state: state.clone(),
    })
}

impl McpTool for CadTool {
    fn name(&self) -> &str {
        self.name
    }
    fn call(&self, args: &BTreeMap<String, String>) -> ToolOutcome {
        self.invoke(args)
            .unwrap_or_else(|e| ToolOutcome::Err(ToolErrorCode::InvalidArgument, e))
    }
}

impl CadTool {
    fn invoke(&self, args: &BTreeMap<String, String>) -> Result<ToolOutcome, String> {
        let board = args.get("boardId").map(String::as_str);
        let field = match self.name {
            "cad_inspect" => "offset",
            "cad_edit" => "operations",
            _ => "id",
        };
        if args.keys().any(|k| {
            k != "boardId" && k != field && !(k == "revision" && self.name != "cad_inspect")
        }) {
            return Err("unexpected CAD argument".into());
        }
        if self.name == "cad_inspect" {
            let offset = args
                .get(field)
                .map(|s| s.parse())
                .transpose()
                .map_err(|_| "invalid offset")?
                .unwrap_or(0);
            return Ok(ToolOutcome::OkJson(
                self.state.cad_inspect(board, offset)?.to_string(),
            ));
        }
        if let Some(rev) = args.get("revision") {
            if rev.parse::<u64>().ok() != Some(self.state.revision) {
                return Err("drawing changed, call cad_inspect again".into());
            }
        }
        let arg = args.get(field).ok_or_else(|| format!("missing {field}"))?;
        let ops = if self.name == "cad_delete" {
            if arg.is_empty() || arg.contains(';') || arg.contains(char::is_whitespace) {
                return Err("expected one id".into());
            }
            format!("DELETE {arg}")
        } else {
            if arg.split([';', '\n']).any(|line| {
                line.split_whitespace()
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("delete"))
            }) {
                return Err("use cad_delete to remove an object".into());
            }
            arg.clone()
        };
        let (cmd, preview) = self.state.cad_command(board, &ops)?;
        Ok(ToolOutcome::OkJsonWithCommand(
            serde_json::json!({"preview":preview,"verify":"cad_inspect"}).to_string(),
            cmd,
        ))
    }
}
