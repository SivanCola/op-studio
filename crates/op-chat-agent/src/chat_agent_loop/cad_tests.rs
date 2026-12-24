//! Only the SSE model is scripted. Tool dispatch, editor state and undo are real.
use super::{
    tests::{run_loop_collect, serve_sse_script},
    *,
};
use crate::chat_canvas_tools::{chat_tool_defs, execute_chat_tool};
use op_editor_core::EditorState;
use std::sync::Mutex;

struct Canvas(Mutex<EditorState>);
impl ChatToolExecutor for Canvas {
    fn execute(&self, name: &str, args: &str) -> ChatToolResult {
        execute_chat_tool(&mut self.0.lock().unwrap(), name, args).0
    }
}

fn turn(id: u32, name: &str, args: Value) -> String {
    let call = json!({"index":0,"id":format!("c{id}"),"type":"function","function":{"name":name,"arguments":args.to_string()}});
    let delta = json!({"choices":[{"delta":{"tool_calls":[call]}}]});
    let stop = json!({"choices":[{"delta":{},"finish_reason":"tool_calls"}]});
    format!("data: {delta}\n\ndata: {stop}\n\ndata: [DONE]\n\n")
}

#[test]
fn cad_chinese_follow_up_edits_a_manual_hole_and_rechecks_the_diameter() {
    let mut state = EditorState::starter();
    state.cad_start();
    state
        .cad
        .as_mut()
        .unwrap()
        .set_tool(op_editor_core::cad_2d::CadTool::Circle);
    for arg in ["6,6", "1.6"] {
        state.cad.as_mut().unwrap().input = arg.to_string();
        assert!(state.cad_confirm(None, None, 0));
    }
    let initial = state.cad_inspect(None, 0).unwrap();
    let id = initial["objects"][0]["id"].as_str().unwrap();
    let msg = "把这个孔的直径改成 4 毫米，并向左移动 2 毫米";
    let ops = format!("RADIUS {id} 2; MOVE {id} -2,0");
    let (base,requests)=serve_sse_script(vec![
        turn(1,"cad_inspect",json!({})),
        turn(2,"cad_edit",json!({"operations":ops,"revision":initial["revision"]})),
        turn(3,"cad_inspect",json!({})),
        "data: {\"choices\":[{\"delta\":{\"content\":\"完成\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".to_owned(),
    ]);
    let canvas = Arc::new(Canvas(Mutex::new(state)));
    let cfg = AgentLoopConfig {
        url: format!("{base}/chat/completions"),
        api_key: "sk-test".into(),
        model: "gpt-test".into(),
        system_prompt: op_ai_skills::cad_skill(msg, true).unwrap().into(),
        history: vec![],
        user_prompt: msg.into(),
        attachments: vec![],
        max_output_tokens: 512,
        tools: chat_tool_defs(),
        executor: canvas.clone(),
        max_turns: 5,
        finalize_on_exit: false,
        disable_thinking: false,
        dial_policy: crate::provider_dial::EndpointDialPolicy::Trusted,
    };
    let (outcome, _) = run_loop_collect(cfg, false);
    assert_eq!(outcome, Ok(true));
    let wire = requests.try_iter().collect::<Vec<_>>();
    assert_eq!(wire.len(), 4);
    assert!(wire[1].contains(id));
    let mut state = canvas.0.lock().unwrap();
    let drawing = state.cad_inspect(None, 0).unwrap();
    let hole = &drawing["objects"][0];
    assert_eq!(hole["id"], id);
    assert_eq!(hole["center"], json!([4., 6.]));
    assert_eq!(hole["radius"], 2.);
    assert!(state.undo());
    assert_eq!(
        state.cad_inspect(None, 0).unwrap()["objects"],
        initial["objects"]
    );
}

#[test]
fn cad_rejects_stale_edits_and_deletion_without_delete_access() {
    let mut s = EditorState::starter();
    let (r, changed) = execute_chat_tool(
        &mut s,
        "cad_edit",
        r#"{"operations":"RECT 0,0 80,50; CIRCLE 6,6 1.6"}"#,
    );
    assert!(changed, "{}", r.content);
    let id = s.cad_inspect(None, 0).unwrap()["objects"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let initial = (*s.doc).clone();
    for args in [
        json!({"revision":s.revision+1,"operations":"RECT 1,1 2,2"}),
        json!({"operations":format!("MOVE {id} 2,2; DeLeTe {id}")}),
        json!({"operations":format!("MOVE {id} 1,0; RADIUS {id} -2")}),
    ] {
        let (r, m) = execute_chat_tool(&mut s, "cad_edit", &args.to_string());
        assert!(r.is_error && !m);
        assert_eq!(*s.doc, initial);
    }
    assert_eq!(
        crate::chat_canvas_tools::chat_tool_level("cad_delete"),
        Some("delete")
    );
    assert!(execute_chat_tool(&mut s, "cad_delete", &json!({"id":id}).to_string()).1);
    assert_eq!(s.cad_inspect(None, 0).unwrap()["count"], 1);
}
