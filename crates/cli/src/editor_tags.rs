//! Private, one-request editor helper. It receives text, never a file path.

use igneous_core::labels;
use serde_json::{json, Value};
use std::io::{self, Read};
use std::process::ExitCode;

const MAX_REQUEST: usize = 1024 * 1024;

pub(super) fn run() -> ExitCode {
    let response = match handle(io::stdin().lock()) {
        Ok(edit) => json!({"version": 1, "edit": edit}),
        Err(error) => json!({"version": 1, "error": error}),
    };
    match super::wire(response) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn handle(input: impl Read) -> Result<Value, String> {
    let mut request = Vec::new();
    input
        .take(MAX_REQUEST as u64 + 1)
        .read_to_end(&mut request)
        .map_err(|error| error.to_string())?;
    if request.len() > MAX_REQUEST {
        return Err("tag edit request exceeds 1 MiB".into());
    }
    let request: Value =
        serde_json::from_slice(&request).map_err(|_| "invalid tag edit request")?;
    let source = request["source"]
        .as_str()
        .ok_or("missing frontmatter text")?;
    let raw = request["tags_json"].as_str().ok_or("missing tags array")?;
    let tags: Vec<String> =
        serde_json::from_str(raw).map_err(|_| "tags must be a JSON array of strings")?;
    Ok(match labels::edit(source, &tags)? {
        Some(edit) => json!({
            "start": edit.range.start, "end": edit.range.end, "replacement": edit.replacement,
        }),
        None => Value::Null,
    })
}
