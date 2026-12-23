use std::cell::Cell;

use crate::import_warning::ImportWarning;
use crate::resources::ResourceBudget;
use crate::{import_html_with_resources, HtmlImportOptions};

#[test]
fn stylesheet_request_budget_caps_fetches_above_normal_project_sizes() {
    let mut budget = ResourceBudget::default();
    let mut warnings = Vec::<ImportWarning>::new();
    for _ in 0..1_024 {
        assert!(budget.take(&mut warnings));
    }
    for _ in 0..16 {
        assert!(!budget.take(&mut warnings));
    }

    let links = (0..1_040)
        .map(|index| format!(r#"<link rel="stylesheet" href="{index}.css">"#))
        .collect::<String>();
    let html = format!("<head>{links}</head><body><p>ok</p></body>");
    let fetched = Cell::new(0usize);
    let fetcher = |_: &str| {
        fetched.set(fetched.get() + 1);
        Some(Vec::new())
    };
    let result = import_html_with_resources(
        &html,
        &HtmlImportOptions {
            base_url: Some("https://a.dev/index.html".into()),
            ..Default::default()
        },
        Some(&fetcher),
        None,
    );

    assert_eq!(fetched.get(), 1_024);
    assert_eq!(result.nodes.len(), 1);
}
