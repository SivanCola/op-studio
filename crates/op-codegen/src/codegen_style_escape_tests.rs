//! Regression tests: authored CSS variable values and theme axis names /
//! values must not break out of `<style>` blocks in HTML, Vue, or Svelte.

use std::collections::BTreeMap;

use jian_ops_schema::variable::{
    ThemedValue, VariableDefinition, VariableKind, VariableScalar, VariableValue,
};
use jian_ops_schema::PenDocument;

use crate::{Codegen, CssVariables, Html, Svelte, Vue};

fn doc_with_variables(variables: Vec<(&str, VariableDefinition)>) -> PenDocument {
    let mut doc = jian_ops_schema::load_str(
        r#"{"version":"1.0","children":[{"type":"rectangle","id":"box","width":100,"height":50}]}"#,
    )
    .expect("base document")
    .value;
    doc.variables = Some(
        variables
            .into_iter()
            .map(|(name, def)| (name.to_string(), def))
            .collect(),
    );
    doc
}

fn string_var(value: &str) -> VariableDefinition {
    VariableDefinition {
        kind: VariableKind::Color,
        value: VariableValue::Scalar(VariableScalar::Str(value.to_string())),
    }
}

fn style_inner(output: &str) -> &str {
    assert_eq!(
        output.to_ascii_lowercase().matches("<style").count(),
        1,
        "expected exactly one opening style tag: {output}"
    );
    assert_eq!(
        output.to_ascii_lowercase().matches("</style").count(),
        1,
        "expected exactly one closing style tag: {output}"
    );
    let start = output.find("<style>").expect("style open") + "<style>".len();
    let end = output[start..].find("</style>").expect("style close") + start;
    &output[start..end]
}

#[test]
fn css_variable_values_cannot_break_out_of_style_blocks() {
    let doc = doc_with_variables(vec![
        (
            "accent",
            string_var("red;</style><script>alert(1)</script>"),
        ),
        ("bg", string_var("#fff; } body { content: '</style>' } /*")),
    ]);

    for output in [
        Html.generate(&doc),
        Vue.generate(&doc),
        Svelte.generate(&doc),
    ] {
        let css = style_inner(&output);
        assert!(!css.contains('<'), "style block contains '<': {css}");
        assert!(!css.contains('>'), "style block contains '>': {css}");
        assert!(
            !output.contains("<script>alert(1)</script>"),
            "script breakout survived: {output}"
        );
        assert!(css.contains("--accent:"), "declaration kept: {css}");
    }
}

#[test]
fn theme_selectors_cannot_break_out_of_style_blocks() {
    let mut dark_theme = BTreeMap::new();
    dark_theme.insert("mode".to_string(), "dark".to_string());
    let mut hostile_theme = BTreeMap::new();
    hostile_theme.insert(
        "mode\"]{}</style><script>alert(2)</script>".to_string(),
        "dark\"]{}</style><script>alert(1)</script>\n\\".to_string(),
    );
    let def = VariableDefinition {
        kind: VariableKind::Color,
        value: VariableValue::Themed(vec![
            ThemedValue {
                value: VariableScalar::Str("#ffffff".into()),
                theme: Some(dark_theme),
            },
            ThemedValue {
                value: VariableScalar::Str("#000000".into()),
                theme: Some(hostile_theme),
            },
        ]),
    };
    let doc = doc_with_variables(vec![("bg", def)]);
    let css_only = CssVariables.generate(&doc);
    assert!(css_only.contains(":root[data-mode=\"dark\"]"));

    for output in [
        Html.generate(&doc),
        Vue.generate(&doc),
        Svelte.generate(&doc),
    ] {
        let css = style_inner(&output);
        assert!(!css.contains('<'), "style block contains '<': {css}");
        assert!(!css.contains('>'), "style block contains '>': {css}");
        assert!(
            !output.contains("<script>alert(1)</script>")
                && !output.contains("<script>alert(2)</script>"),
            "script breakout survived: {output}"
        );
    }
}

#[test]
fn css_variables_keep_valid_color_length_font_and_var_tokens() {
    let doc = doc_with_variables(vec![
        ("primary", string_var("#2563eb")),
        ("surface", string_var("rgb(10, 20, 30)")),
        ("gap", string_var("16px")),
        ("font-body", string_var("Inter, sans-serif")),
        ("ref-color", string_var("var(--primary, #fff)")),
    ]);
    let css = CssVariables.generate(&doc);
    for expected in [
        "--primary: #2563eb;",
        "--surface: rgb(10, 20, 30);",
        "--gap: 16px;",
        "--font-body: Inter, sans-serif;",
        "--ref-color: var(--primary, #fff);",
    ] {
        assert!(css.contains(expected), "missing {expected}: {css}");
    }
}

#[test]
fn css_values_preserve_cjk_font_names_calc_operators_and_unicode_axes() {
    let mut cjk_theme = BTreeMap::new();
    cjk_theme.insert("主题".to_string(), "深色".to_string());
    let doc = doc_with_variables(vec![
        ("font-cjk", string_var("思源黑体, sans-serif")),
        ("size-calc", string_var("calc(2 * 8px + 10% / 2)")),
        (
            "themed-gap",
            VariableDefinition {
                kind: VariableKind::String,
                value: VariableValue::Themed(vec![ThemedValue {
                    value: VariableScalar::Str("calc(4 * 2px)".into()),
                    theme: Some(cjk_theme),
                }]),
            },
        ),
    ]);
    let css = CssVariables.generate(&doc);
    for expected in [
        "--font-cjk: 思源黑体, sans-serif;",
        "--size-calc: calc(2 * 8px + 10% / 2);",
        ":root[data-主题=\"深色\"]",
        "--themed-gap: calc(4 * 2px);",
    ] {
        assert!(css.contains(expected), "missing {expected}: {css}");
    }
}

#[test]
fn css_values_block_comments_url_and_javascript_vectors() {
    let doc = doc_with_variables(vec![(
        "evil",
        string_var("red; } a { x: url(javascript:alert(1)) /* */ URL( https://evil )"),
    )]);
    for output in [
        Html.generate(&doc),
        Vue.generate(&doc),
        Svelte.generate(&doc),
    ] {
        let css = style_inner(&output).to_ascii_lowercase();
        assert!(!css.contains("url("), "url( vector survived: {css}");
        assert!(!css.contains("javascript:"), "javascript: survived: {css}");
        assert!(!css.contains("</style><"), "style breakout survived: {css}");
        let declaration = css
            .lines()
            .find(|line| line.contains("--evil:"))
            .expect("declaration kept");
        assert!(
            !declaration.contains("/*") && !declaration.contains("*/"),
            "comment delimiter survived on declaration: {declaration}"
        );
    }
}

#[test]
fn css_values_normalize_multiline_calc_whitespace() {
    assert_eq!(
        crate::sanitize_css_value("calc(2 * 8px\n  + 4px)"),
        "calc(2 * 8px   + 4px)"
    );
    assert_eq!(
        crate::sanitize_css_value("calc(100%\t-\r\n20px\x0C- 1px)"),
        "calc(100% -  20px - 1px)"
    );

    let doc = doc_with_variables(vec![
        ("size-add", string_var("calc(2 * 8px\n\t+ 4px)")),
        ("size-sub", string_var("calc(100%\r\n- 16px)")),
    ]);
    for output in [
        Html.generate(&doc),
        Vue.generate(&doc),
        Svelte.generate(&doc),
    ] {
        let css = style_inner(&output);
        assert!(
            css.contains("--size-add: calc(2 * 8px  + 4px);"),
            "multiline calc addition lost spacing: {css}"
        );
        assert!(
            css.contains("--size-sub: calc(100%  - 16px);"),
            "multiline calc subtraction lost spacing: {css}"
        );
    }
}

#[test]
fn css_values_cannot_reconstruct_forbidden_tokens() {
    use crate::sanitize_css_value;

    // `ur/**/l(` spliced into `url(` after one sequential pass of `/*` then
    // `*/`; the fixed-point loop strips the reconstructed `url(` next pass.
    assert_eq!(sanitize_css_value("ur/**/l("), "");
    assert_eq!(sanitize_css_value("javajavascript:script:"), "");
    assert_eq!(sanitize_css_value("<</style>/style>"), "/style/style");

    let hostile = [
        "ur/*x*/l(javascript:alert(1))",
        "ur/**/l(javascript:alert(1))",
        "java/*x*/script:alert(1)",
        "javajavascript:script:alert(1)",
        "<</style>/style>",
        "</style</style>",
        "u/**/rl(URL(https://evil.example))",
        "/*/**/*/ */ /*",
        "javajavajavascript:script:script:",
    ];
    for input in hostile {
        let out = sanitize_css_value(input);
        let lower = out.to_ascii_lowercase();
        for bad in [
            "<",
            ">",
            ";",
            "{",
            "}",
            "\"",
            "'",
            "\\",
            "/*",
            "*/",
            "url(",
            "javascript:",
            "</style",
        ] {
            assert!(
                !lower.contains(bad),
                "input {input:?} left forbidden token {bad:?} in {out:?}"
            );
        }
    }

    let doc = doc_with_variables(vec![
        ("h0", string_var(hostile[0])),
        ("h1", string_var(hostile[1])),
        ("h2", string_var(hostile[2])),
        ("h3", string_var(hostile[3])),
        ("h4", string_var(hostile[4])),
        ("h5", string_var(hostile[5])),
        ("h6", string_var(hostile[6])),
        ("h7", string_var(hostile[7])),
        ("h8", string_var(hostile[8])),
    ]);
    for output in [
        Html.generate(&doc),
        Vue.generate(&doc),
        Svelte.generate(&doc),
    ] {
        let css = style_inner(&output).to_ascii_lowercase();
        assert!(!css.contains("url("), "rebuilt url( survived: {css}");
        assert!(
            !css.contains("javascript:"),
            "rebuilt javascript: survived: {css}"
        );
        for (i, _) in hostile.iter().enumerate() {
            let declaration = css
                .lines()
                .find(|line| line.trim_start().starts_with(&format!("--h{i}:")))
                .expect("declaration kept");
            assert!(
                !declaration.contains("/*") && !declaration.contains("*/"),
                "comment delimiter survived on declaration: {declaration}"
            );
        }
    }
}

#[test]
fn html_preserves_explicit_line_breaks_without_interpreting_markup() {
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.0","children":[
      {"id":"multi","type":"text","content":"first\n<second>"},
      {"id":"single","type":"text","content":"third"}]}"#,
    )
    .unwrap()
    .value;
    let html = Html.generate(&doc);
    assert_eq!(html.matches("white-space:pre-wrap").count(), 1);
    assert!(html.contains("first\n&lt;second&gt;"));
}
