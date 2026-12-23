//! pen.dev page nodes → `.op` pages (issue #362).
//!
//! Since schema 2.28 a pen.dev document's root `children` are `type: "page"`
//! entries, each a separate canvas, instead of the drawn nodes themselves.
//! `.op` keeps its canvases in the top-level `pages` table, and `page` is not
//! a node type the canonical schema knows, so one such entry used to reject
//! the whole file.

use serde_json::{json, Map, Value};

/// Move every root-level page entry into the document's `pages` table.
/// Returns whether anything changed.
///
/// Not gated on the document version: no `.op` writer ever emitted a `page`
/// node, so its presence alone identifies the shape.
pub(super) fn lift_page_nodes(root: &mut Value) -> bool {
    let Some(root) = root.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(children)) = root.get_mut("children") else {
        return false;
    };
    if !children.iter().any(is_page) {
        return false;
    }
    let (entries, loose): (Vec<Value>, Vec<Value>) =
        std::mem::take(children).into_iter().partition(is_page);

    let mut pages = match root.remove("pages") {
        Some(Value::Array(pages)) => pages,
        _ => Vec::new(),
    };
    let first_lifted = pages.len();
    for entry in entries {
        if let Value::Object(mut page) = entry {
            complete_page(&mut page, pages.len() + 1);
            pages.push(Value::Object(page));
        }
    }
    // The schema allows only pages here. A stray sibling still gets drawn,
    // on the first canvas, rather than vanishing behind the page table.
    if let Some(Value::Array(target)) = pages
        .get_mut(first_lifted)
        .and_then(|page| page.get_mut("children"))
    {
        target.extend(loose);
    }
    root.insert("pages".to_string(), Value::Array(pages));
    true
}

fn is_page(node: &Value) -> bool {
    node.get("type").and_then(Value::as_str) == Some("page")
}

/// Drop the node tag and fill in the fields a `.op` page requires but
/// pen.dev leaves optional.
fn complete_page(page: &mut Map<String, Value>, number: usize) {
    page.remove("type");
    if !page.get("id").is_some_and(Value::is_string) {
        page.insert("id".to_string(), json!(format!("page-{number}")));
    }
    if !page.get("name").is_some_and(Value::is_string) {
        page.insert("name".to_string(), json!(format!("Page {number}")));
    }
    if !page.get("children").is_some_and(Value::is_array) {
        page.insert("children".to_string(), json!([]));
    }
}

#[cfg(test)]
#[path = "pen_dev_pages_tests.rs"]
mod tests;
