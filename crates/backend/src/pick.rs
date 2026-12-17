use igneous_core::{index::Index, labels::Filter, related, search, workspace::Workspace};
use serde_json::{json, Map, Value};
use std::{collections::BTreeSet, io};

const MAX_ROWS: usize = 128;

pub(crate) enum Query {
    Documents { query: String, tag: Option<String> },
    Grep(String),
    Labels,
    Backlinks(String),
    Related(String),
}

impl Query {
    pub(crate) fn parse(params: &Map<String, Value>) -> Option<Self> {
        let kind = params.get("kind")?.as_str()?;
        let string = |key| {
            params
                .get(key)?
                .as_str()
                .filter(|value| value.len() <= super::MAX_PATH_BYTES && !value.contains('\0'))
        };
        match kind {
            "documents"
                if params
                    .keys()
                    .all(|key| matches!(key.as_str(), "kind" | "query" | "tag")) =>
            {
                let query = if params.contains_key("query") {
                    string("query")?
                } else {
                    ""
                };
                let tag = if params.contains_key("tag") {
                    let tag = string("tag")?;
                    if tag.is_empty() || tag.trim() != tag {
                        return None;
                    }
                    Some(tag.to_owned())
                } else {
                    None
                };
                Some(Self::Documents {
                    query: query.into(),
                    tag,
                })
            }
            "grep" if params.len() == 2 => Some(Self::Grep(
                string("query").filter(|value| !value.is_empty())?.into(),
            )),
            "labels" if params.len() == 1 => Some(Self::Labels),
            "backlinks" if params.len() == 2 => {
                Some(Self::Backlinks(super::source_path(params)?.into()))
            }
            "related" if params.len() == 2 => {
                Some(Self::Related(super::source_path(params)?.into()))
            }
            _ => None,
        }
    }

    pub(crate) fn run(self, workspace: &Workspace) -> io::Result<Option<Value>> {
        let index = Index::build(workspace, &[])?;
        let items = match self {
            Self::Documents { query, tag } => {
                let exact: Vec<_> = tag.as_deref().into_iter().collect();
                let filter = || Filter {
                    all: &exact,
                    ..Filter::default()
                };
                let row = |doc: &igneous_core::index::Document| json!({"path":doc.path,"title":doc.title});
                match search::fuzzy(&index, &query, filter()) {
                    Some(docs) => bounded(docs.into_iter().map(row)),
                    None => bounded(index.documents(filter()).map(row)),
                }
            }
            Self::Grep(text) => bounded(
                search::grep_prefix(workspace, &index, &text, MAX_ROWS + 1)?
                    .into_iter()
                    .map(|row| json!({"path":row.path,"line":row.line,"text":row.text})),
            ),
            Self::Labels => {
                let tags: BTreeSet<_> = index
                    .documents(Filter::default())
                    .flat_map(|doc| &doc.tags)
                    .collect();
                bounded(tags.into_iter().map(|tag| json!({"tag":tag})))
            }
            Self::Backlinks(source) => {
                if !index
                    .documents(Filter::default())
                    .any(|doc| doc.path == source)
                {
                    return Ok(None);
                }
                bounded(
                    index
                        .links()
                        .backlinks(&source)
                        .iter()
                        .map(|path| json!({"path":path})),
                )
            }
            Self::Related(source) => {
                let Some(ranked) = related::rank(&index, &source) else {
                    return Ok(None);
                };
                bounded(ranked.into_iter().map(|row| {
                    json!({
                        "path":row.path,"score":row.score,"shared_tags":row.shared_tags,
                        "incoming":row.incoming,"outgoing":row.outgoing
                    })
                }))
            }
        };
        Ok(Some(items))
    }
}

fn bounded(items: impl Iterator<Item = Value>) -> Value {
    let mut items: Vec<_> = items.take(MAX_ROWS + 1).collect();
    let truncated = items.len() > MAX_ROWS;
    items.truncate(MAX_ROWS);
    json!({"items":items,"truncated":truncated})
}
