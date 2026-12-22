use crate::{Codegen, Html};

fn source() -> jian_ops_schema::PenDocument {
    jian_ops_schema::load_str(
        r#"{"version":"1.1","children":[
          {"type":"frame","id":"home","screen":"/","x":100,"width":240,"height":180,"children":[
            {"type":"rectangle","id":"card","width":60,"height":40,"animations":[{
              "trigger":"manual","id":"reveal","durationMs":200,
              "keyframes":[{"offset":0,"opacity":0.4},{"offset":1,"opacity":1}]}]},
            {"type":"rectangle","id":"trigger","width":60,"height":40,"events":{"onTap":[
              {"play_motion":{"target":"card","animation":"reveal","mode":"restart"}}]}},
            {"type":"rectangle","id":"detail-button","width":60,"height":40,"events":{"onTap":[
              {"push":{"path":"'/detail'","transition":{"kind":"slideUp","durationMs":320}}}]}}
          ]},
          {"type":"frame","id":"detail","screen":"/detail","x":400,"width":240,"height":180,"children":[
            {"type":"rectangle","id":"back","width":60,"height":40,"events":{"onTap":[{"pop":null}]}}
          ]}
        ]}"#,
    )
    .unwrap()
    .value
}

#[test]
fn html_wires_manual_motion_and_routes_as_data() {
    let html = Html.generate(&source());
    assert!(html.contains("data-op-stage "));
    assert!(html.contains("data-op-screen=\"/detail\" hidden inert"));
    assert!(html.contains("data-op-target=\"card\""));
    assert!(html.contains(r#""animation":"reveal""#));
    assert!(html.contains(r#""path":[[3,"/detail"],[32]]"#));
    assert!(html.contains("role=\"button\" tabindex=\"0\""));
    assert!(html.contains("window.opPlayMotion?.(target.element, action.animation, action.mode)"));
    assert!(html.contains("\"duration\":320"));
    assert!(html.contains("\"outgoing_on_top\":true"));
}

fn program(html: &str) -> serde_json::Value {
    let (_, block) = html.split_once(r#"id="op-prototype">"#).unwrap();
    serde_json::from_str(block.split_once("</script>").unwrap().0).unwrap()
}

#[test]
fn dynamic_routes_and_nested_chains_compile_as_data() {
    let doc = jian_ops_schema::load_str(include_str!(
        "../../op-preview-core/tests/fixtures/motion/html_dynamic_prototype.op"
    ))
    .unwrap()
    .value;
    let html = Html.generate(&doc);
    let wire = program(&html);
    assert!(html.contains(r#"data-op-screen="/alternate" hidden inert"#));
    let actions = &wire["nodes"]["launch"]["events"]["onTap"];
    assert_eq!(actions[0]["op"], "toggle");
    assert_eq!(actions[1]["then"][1]["op"], "parallel");
    assert_eq!(actions[1]["then"][1]["branches"][1][0]["ms"], 128);
    assert_eq!(actions[1]["then"][3]["then"][0]["op"], "push");
    assert_eq!(
        wire["nodes"]["next"]["events"]["onTap"][3]["then"][0]["op"],
        "replace"
    );
}

#[test]
fn authored_script_markup_stays_data_and_disallowed_actions_skip() {
    let mut value = serde_json::to_value(source()).unwrap();
    value["children"][0]["children"][1]["events"]["onTap"] = serde_json::json!([
        {"fetch":{"url":"'/external'"}},
        {"set":{"$app.label":"'x</script><script>alert(1)</script>'"}},
        {"push":"$app.nextScreen"}
    ]);
    let doc = jian_ops_schema::load_str(&value.to_string()).unwrap().value;
    let html = Html.generate(&doc);
    assert!(!html.contains("x</script>"));
    assert_eq!(
        program(&html)["nodes"]["trigger"]["events"]["onTap"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn prototypes_export_a_seekable_clock_alongside_live_playback() {
    let html = Html.generate(&source());
    assert_eq!(
        html.matches("window.setFrame = function setFrame(frameIndex, fps)")
            .count(),
        1
    );
    for marker in [
        "window.springPop",
        "window.springSnappy",
        "animation.currentTime",
        "window.opResumeMotion",
        "clock.advance",
        "requestAnimationFrame(tick)",
    ] {
        assert!(html.contains(marker), "missing {marker}");
    }
    // Screen transitions still animate without any CSS clips.
    let mut routes = serde_json::to_value(source()).unwrap();
    routes["children"][0]["children"][0]["animations"] = serde_json::json!([]);
    let routes = jian_ops_schema::load_str(&routes.to_string())
        .unwrap()
        .value;
    let html = Html.generate(&routes);
    assert!(!html.contains("@keyframes"));
    assert!(html.contains("<script data-op-frame-clock>"));
}

#[test]
fn motionless_exports_keep_text_and_interactions_without_a_frame_clock() {
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.1","children":[
          {"type":"text","id":"label","content":"Dismiss","fontSize":24,
           "fontWeight":"bold","lineHeight":1.25,"events":{"onTap":[{"hide":"label"}]}}
        ]}"#,
    )
    .unwrap()
    .value;
    let html = Html.generate(&doc);
    assert!(html.contains("font-size:24px;font-weight:700;line-height:1.25"));
    assert_eq!(
        program(&html)["nodes"]["label"]["events"]["onTap"][0]["op"],
        "hide"
    );
    for page in [Html.generate(&crate::tests::empty_doc()), html] {
        assert!(!page.contains("data-op-frame-clock"));
        assert!(!page.contains("window.setFrame"));
    }
}

#[test]
fn frame_clock_seeks_by_time_and_resumes_only_running_clips() {
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.1","children":[{"type":"rectangle","id":"hero","animations":[
          {"trigger":"mount","durationMs":1000,"keyframes":[{"offset":0,"opacity":0},{"offset":1,"opacity":1}]}
        ]}]}"#,
    )
    .unwrap()
    .value;
    let html = Html.generate(&doc);
    let (_, script) = html.split_once("<script data-op-frame-clock>").unwrap();
    let (script, _) = script.split_once("</script>").unwrap();
    // Execute the exported script with a minimal Web Animations API when Node is available.
    let check = r#"
const assert = require("node:assert/strict");
const clip = playState => ({
  playState,
  pause() { this.playState = "paused"; },
  play() { this.playState = "running"; },
});
const running = clip("running"), paused = clip("paused");
const attrs = new Set();
const window = {};
require("node:vm").runInNewContext(process.argv[1], {
  window, location: {search: ""}, URLSearchParams, performance: {now: () => 1234},
  document: {
    getAnimations: () => [running, paused],
    documentElement: {setAttribute: key => attrs.add(key), removeAttribute: key => attrs.delete(key)},
  },
});
const {setFrame, opFrameClock, opResumeMotion} = window;
assert.throws(() => setFrame(-1), {name: "RangeError"});
assert.equal(opFrameClock.capturing(), false);
for (const [frame, fps] of [[15, 30], [30, 60], [6, 12], [12, 24]]) {
  assert.equal(setFrame(frame, fps), 500);
  assert.equal(running.currentTime, 500);
  assert.equal(running.playState, "paused");
}
assert.ok(attrs.has("data-op-capture"));
assert.equal(setFrame(6), 100);
for (const args of [[1.5], [NaN], [2 ** 53], [1, 0], [1, -2], [1, Infinity], [1, NaN]]) {
  assert.throws(() => setFrame(...args), {name: "RangeError"});
}
assert.equal(running.currentTime, 100);
assert.equal(opFrameClock.now(), 100);
opResumeMotion();
assert.equal(attrs.has("data-op-capture"), false);
assert.equal(opFrameClock.now(), 1234);
assert.equal(running.playState, "running");
assert.equal(paused.playState, "paused");
"#;
    let result = std::process::Command::new("node")
        .args(["-e", check, script])
        .output();
    if matches!(&result, Err(err) if err.kind() == std::io::ErrorKind::NotFound) {
        eprintln!("Node unavailable, skipping frame clock execution");
        return;
    }
    let output = result.expect("run the exported clock in Node");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
