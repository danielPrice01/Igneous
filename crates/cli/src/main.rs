mod args;
mod editor_tags;
mod graph_matrix;
mod handoff;
mod media;
mod tui;

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use args::{Action, Command, Options};
use igneous_core::bibliography;
use igneous_core::graph::Graph;
use igneous_core::index::{Diagnostic, Document, Index};
use igneous_core::labels::Filter;
use igneous_core::metadata::Value as Metadata;
use igneous_core::query::DocumentFilter;
use igneous_core::related;
use igneous_core::search;
use igneous_core::workspace::Workspace;
use serde_json::{json, Value};

fn main() -> ExitCode {
    let argv: Vec<_> = std::env::args_os().skip(1).collect();
    if let [flag, root, path] = argv.as_slice() {
        if flag == "--_editor-pdf-v1" {
            let root = std::path::Path::new(root);
            let permitted = root.is_absolute()
                && Workspace::configured(root, Some(root)).is_ok_and(|ws| {
                    path.to_str().is_some_and(|name| ws.portable_path(name))
                        && std::path::Path::new(path)
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
                });
            return if permitted {
                plain("pdf-v1")
            } else {
                ExitCode::FAILURE
            };
        }
    }
    if argv.first().is_some_and(|a| a == "--_editor-image-v1") {
        return match media::editor_image(&argv[1..]) {
            Some(value) => ExitCode::from(u8::from(wire(value).is_err())),
            _ => ExitCode::FAILURE,
        };
    }
    if argv.len() == 1 && argv[0] == "--_editor-tags-v1" {
        return editor_tags::run();
    }
    // Honor JSON on invalid leading option combinations, including --help --json.
    let json_in_prefix = argv
        .iter()
        .take_while(|arg| arg.to_string_lossy().starts_with('-'))
        .any(|arg| arg == "--json");
    let no_arguments = argv.is_empty();
    let mut machine = false;
    let response = match args::parse(argv.into_iter(), &mut machine) {
        Ok(Action::Help(command)) => return plain(&args::help(command)),
        Ok(Action::Version) => return plain(concat!("igneous ", env!("CARGO_PKG_VERSION"), "\n")),
        Ok(Action::Workspace {
            root,
            command,
            options,
        }) => execute(root, command, *options),
        Err(message) => Err(Failure::new(2, "usage", message)),
    };
    let (status, printed) = match (response, machine || json_in_prefix) {
        (Ok((data, _)), true) => (0, wire(json!({"schema_version":1, "ok":true, "data":data}))),
        (Ok((_, human)), false) => (0, human_lines(&mut io::stdout().lock(), &human)),
        (Err(failure), true) => (
            failure.status,
            wire(json!({"schema_version":1, "ok":false, "error":failure.value})),
        ),
        (Err(failure), false) if no_arguments => (
            failure.status,
            io::stderr().lock().write_all(args::help(None).as_bytes()),
        ),
        (Err(failure), false) => (
            failure.status,
            human_lines(&mut io::stderr().lock(), &failure.human),
        ),
    };
    if printed.is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::from(status)
}

fn plain(text: &str) -> ExitCode {
    if io::stdout().lock().write_all(text.as_bytes()).is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn wire(response: Value) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &response)?;
    stdout.write_all(b"\n")?;
    stdout.flush()
}

fn human_lines(output: &mut impl Write, lines: &[String]) -> io::Result<()> {
    for line in lines {
        for character in line.chars() {
            if character.is_control() {
                write!(output, "{}", character.escape_default())?;
            } else {
                write!(output, "{character}")?;
            }
        }
        writeln!(output)?;
    }
    output.flush()
}

type Report = (Value, Vec<String>);

struct Failure {
    status: u8,
    value: Value,
    human: Vec<String>,
}

impl Failure {
    fn new(status: u8, code: &str, message: String) -> Self {
        let mut human = vec![message.clone()];
        if status == 2 {
            human.push("Run igneous --help for usage.".into());
        }
        Self {
            status,
            value: json!({"code":code,"message":message}),
            human,
        }
    }

    fn io(error: impl ToString) -> Self {
        Self::new(3, "io", error.to_string())
    }

    fn with_details(mut self, details: Value, lines: Vec<String>) -> Self {
        self.value["details"] = details;
        self.human.extend(lines);
        self
    }
}

fn execute(root: Option<PathBuf>, command: Command, options: Options) -> Result<Report, Failure> {
    if command == Command::Tui && !(io::stdin().is_terminal() && io::stdout().is_terminal()) {
        return Err(Failure::new(2, "usage", "tui requires a terminal".into()));
    }
    if command == Command::ImportBibtex {
        let (key, metadata) = bibliography::import(options.operand.as_deref().unwrap_or_default())
            .ok_or_else(|| {
                Failure::new(2, "usage", "Invalid or unsupported BibTeX record".into())
            })?;
        let data = json!({"key":key,"metadata":metadata_value(&Metadata::Mapping(metadata))});
        let line = data.to_string();
        return Ok((data, vec![line]));
    }
    let current = std::env::current_dir().map_err(Failure::io)?;
    let workspace = Workspace::configured(&current, root.as_deref()).map_err(Failure::io)?;
    if command == Command::Rename {
        return rename(
            &workspace,
            options.operand.as_deref().expect("FROM"),
            options.destination.as_deref().expect("TO"),
        );
    }
    if command == Command::RenamePlan {
        return rename_plan(
            &workspace,
            options.operand.as_deref().expect("FROM"),
            options.destination.as_deref().expect("TO"),
        );
    }
    if command == Command::New {
        let template = options.template.as_deref().expect("new requires TEMPLATE");
        let path = options.operand.as_deref().expect("new requires PATH");
        workspace
            .create_from_template(template, path)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::InvalidInput {
                    Failure::new(2, "usage", error.to_string())
                } else {
                    Failure::io(error)
                }
            })?;
        return Ok((json!({"path":path}), vec![path.into()]));
    }
    let single_note = match command {
        Command::Inspect | Command::Validate => options.operand.as_deref(),
        _ => None,
    };
    let snapshot = Index::build(&workspace, &[]).and_then(|index| {
        if let Some(error) = index.diagnostics().iter().find(|diagnostic| {
            ((command == Command::CheckLinks || options.unresolved || options.orphans)
                && matches!(
                    diagnostic.code,
                    "document_limit"
                        | "invalid_utf8"
                        | "frontmatter_limit"
                        | "unterminated_frontmatter"
                ))
                || (command != Command::Tui
                    && diagnostic.code == "read_failed"
                    && single_note.is_none_or(|path| diagnostic.path == path))
        }) {
            return Err(io::Error::other(format!(
                "{}: {}",
                error.path, error.message
            )));
        }
        Ok(index)
    });
    if matches!(command, Command::Doctor) {
        let (ok, message) = match snapshot {
            Ok(_) => (true, "workspace can be scanned".into()),
            Err(error) => (false, error.to_string()),
        };
        let checks = json!({"checks":[{"name":"workspace","ok":ok,"message":message}]});
        return if ok {
            Ok((checks, vec![message]))
        } else {
            Err(
                Failure::new(4, "failed_check", "workspace check failed".into())
                    .with_details(checks, vec![message]),
            )
        };
    }
    let index = snapshot.map_err(Failure::io)?;
    match command {
        Command::Doctor => unreachable!("doctor handled above"),
        Command::New | Command::RenamePlan | Command::Rename => unreachable!("handled above"),
        Command::Refresh => {
            let count = index.documents(Filter::default()).count();
            Ok((
                json!({"documents":count}),
                vec![format!("{count} documents")],
            ))
        }
        Command::List | Command::Search | Command::Grep | Command::Graph | Command::Tui => {
            let all: Vec<_> = options.all.iter().map(String::as_str).collect();
            let any: Vec<_> = options.any.iter().map(String::as_str).collect();
            let exclude: Vec<_> = options.exclude.iter().map(String::as_str).collect();
            let labels = Filter {
                all: &all,
                any: &any,
                exclude: &exclude,
            };
            if command == Command::Graph {
                let mut graph = if options.orphans {
                    Graph::from_index(&index)
                        .orphans()
                        .subset(|note| labels.matches(&note.tags))
                } else {
                    Graph::filtered(&index, labels)
                };
                if let Some(center) = &options.center {
                    graph = graph
                        .neighborhood(
                            center,
                            options.depth.unwrap_or(1) as usize,
                            options.limit.map_or(usize::MAX, |n| n as usize),
                        )
                        .ok_or_else(|| {
                            Failure::io(format!("center not in filtered graph: {center}"))
                        })?;
                }
                let unresolved = if options.unresolved {
                    Some(link_issues(&index, graph.nodes.iter().copied(), true)?)
                } else {
                    None
                };
                let (mut data, mut lines) = graph_report(graph);
                if let Some((issues, rows)) = unresolved {
                    lines.push(format!("Unresolved ({}):", issues.len()));
                    lines.extend(rows);
                    data["unresolved"] = Value::Array(issues);
                }
                return Ok((data, lines));
            }
            if command == Command::Tui {
                tui::run(
                    &workspace,
                    Graph::filtered(&index, labels),
                    options.metadata_sort(),
                    options.no_color,
                    options
                        .editor
                        .as_deref()
                        .unwrap_or_else(|| OsStr::new("nvim")),
                    options.nvim_server.as_deref(),
                )
                .map_err(Failure::io)?;
                return Ok((Value::Null, Vec::new()));
            }
            let authors: Vec<_> = options.authors.iter().map(String::as_str).collect();
            let filter = DocumentFilter {
                labels,
                year: options.year,
                status: options.status.as_deref(),
                authors: &authors,
            };
            if let Some(query) = options.operand.as_deref() {
                if command == Command::Grep {
                    let matches = search::grep_with_metadata(&workspace, &index, query, filter)
                        .map_err(Failure::io)?;
                    return Ok(grep_report(matches));
                }
                let documents = search::fuzzy_with_metadata(&index, query, filter)
                    .ok_or_else(|| Failure::new(2, "usage", "QUERY must not be empty".into()))?;
                return Ok(document_report(documents));
            }
            let documents = index
                .documents(Filter::default())
                .filter(|document| filter.matches(document));
            if let Some(sort) = options.metadata_sort() {
                let mut sorted: Vec<_> = documents.collect();
                sort.sort(&mut sorted);
                return Ok(document_report(sorted));
            }
            Ok(document_report(documents))
        }
        Command::ImportBibtex => unreachable!("import handled above"),
        Command::Bibliography => {
            let mut entries = Vec::new();
            let mut skipped = Vec::new();
            for doc in index.documents(Filter::default()) {
                if let Some(line) = doc.metadata.as_ref().and_then(|fields| {
                    bibliography::entry(fields, entries.len() + 1, options.bibtex)
                }) {
                    entries.push(line);
                } else {
                    skipped.push(&doc.path);
                }
            }
            let format = if options.bibtex { "bibtex" } else { "markdown" };
            Ok((
                json!({"entries":entries,"format":format,"skipped":skipped}),
                entries,
            ))
        }
        Command::Duplicates => {
            let report = igneous_core::duplicates::candidates(&index);
            let mut groups = Vec::new();
            let mut lines = Vec::new();
            for ((field, value), paths) in report.groups {
                lines.push(format!("Candidate {field} {value}  {}", paths.join("  ")));
                groups.push(json!({"field":field,"value":value,"paths":paths}));
            }
            for path in &report.skipped {
                lines.push(format!("Skipped {path} (metadata unavailable)"));
            }
            Ok((json!({"groups":groups,"skipped":report.skipped}), lines))
        }
        Command::Tags => {
            let tags: BTreeSet<_> = index
                .documents(Filter::default())
                .flat_map(|doc| doc.tags.iter())
                .collect();
            Ok((json!({"tags":tags}), tags.into_iter().cloned().collect()))
        }
        Command::Related => related_report(
            &index,
            options.operand.as_deref().expect("related requires PATH"),
            options.weights,
        ),
        Command::CheckLinks => check_links(&index, options.operand.as_deref()),
        Command::Inspect | Command::Validate => {
            inspect(&index, command, options.operand.as_deref())
        }
    }
}

fn grep_report(matches: Vec<search::LineMatch<'_>>) -> Report {
    let (matches, lines): (Vec<_>, Vec<_>) = matches
        .into_iter()
        .map(|hit| {
            let line = format!("{}:{}:{}", hit.path, hit.line, hit.text);
            (
                json!({"path":hit.path,"line":hit.line,"text":hit.text}),
                line,
            )
        })
        .unzip();
    (json!({"matches":matches}), lines)
}

fn document_report<'a>(documents: impl IntoIterator<Item = &'a Document>) -> Report {
    let (documents, lines): (Vec<_>, Vec<_>) = documents
        .into_iter()
        .map(|doc| {
            (
                json!({"path":doc.path,"title":doc.title,"tags":doc.tags}),
                format!("{}  {}", doc.path, doc.title),
            )
        })
        .unzip();
    (json!({"documents":documents}), lines)
}

fn graph_report(graph: Graph<'_>) -> Report {
    let nodes: Vec<_> = graph.nodes.iter().map(|node| node.path.as_str()).collect();
    let mut lines = vec![format!("Nodes ({}):", nodes.len())];
    lines.extend(nodes.iter().map(|path| format!("  {path}")));
    lines.push(format!("Edges ({}):", graph.edges.len()));
    let edges: Vec<_> = graph
        .edges
        .iter()
        .map(|edge| {
            lines.push(format!("  {} -> {}", edge.from, edge.to));
            json!({"from":edge.from,"to":edge.to})
        })
        .collect();
    (json!({"nodes":nodes,"edges":edges}), lines)
}

fn related_report(index: &Index, path: &str, weights: Option<[u8; 4]>) -> Result<Report, Failure> {
    let related = related::weighted(index, path, weights.unwrap_or([2, 1, 1, 0]))
        .ok_or_else(|| Failure::io(format!("note not found: {path}")))?;
    let mut lines = vec![format!("Related notes for {path}:")];
    let rows: Vec<_> = related
        .iter()
        .map(|row| {
            let note = &row.note;
            let mut reasons = Vec::new();
            if note.outgoing {
                reasons.push("outgoing link".into());
            }
            if note.incoming {
                reasons.push("incoming link".into());
            }
            if !note.shared_tags.is_empty() {
                reasons.push(format!("shared tags: {}", note.shared_tags.join(", ")));
            }
            if let Some(w) = weights {
                reasons.push(format!(
                    "weights {w:?}, broad tags [{}], references [{}]",
                    row.broad_tags.join(", "),
                    row.shared_references.join(", ")
                ));
            }
            lines.push(format!(
                "  {} ({}): {}",
                note.path,
                note.score,
                reasons.join("; ")
            ));
            let mut data = json!({
                "path":note.path,
                "score":note.score,
                "shared_tags":note.shared_tags,
                "outgoing":note.outgoing,
                "incoming":note.incoming
            });
            if let Some(w) = weights {
                data["broad_tags"] = json!(row.broad_tags);
                data["shared_references"] = json!(row.shared_references);
                data["weights"] = json!(w);
            }
            data
        })
        .collect();
    if rows.is_empty() {
        lines.push("  (no suggestions)".into());
    }
    Ok((json!({"source":path,"related":rows}), lines))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn rename(_: &Workspace, _: &str, _: &str) -> Result<Report, Failure> {
    Err(Failure::io(
        "reviewed rename needs exclusive rename support on macOS/Linux; use rename-plan",
    ))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn rename(workspace: &Workspace, from: &str, to: &str) -> Result<Report, Failure> {
    use std::io::{BufRead, Read};
    let result=workspace.rename_reviewed(from,to,|changes|{
        let answer=format!("APPLY {}",std::process::id());
        let mut lines=vec![format!("Rename {from} -> {to} in {}",workspace.root().display()),format!("Link updates ({}):",changes.len())];
        lines.extend_from_slice(changes);
        lines.push("Originals will remain in a private recovery directory. Close editors first. Replacement files preserve basic Unix mode only. Multi-file publication is not atomic.".into());
        lines.push(format!("Type {answer} and press Enter to confirm, or press Enter to cancel."));
        human_lines(&mut io::stdout().lock(),&lines)?;
        let mut input=String::new();
        io::stdin().lock().take(64).read_line(&mut input)?;
        Ok(input.ends_with('\n') && input.trim_end_matches(['\r','\n'])==answer)
    }).map_err(Failure::io)?;
    let message = match result {
        Some(dir) => format!("Renamed {from} to {to}. Originals and recovery instructions: {dir}"),
        None => "Canceled. No files changed.".into(),
    };
    Ok((Value::Null, vec![message]))
}

fn rename_plan(workspace: &Workspace, from: &str, to: &str) -> Result<Report, Failure> {
    use igneous_core::links::{Problem, Target};
    fn resolution(target: &Result<Target, Problem>) -> Value {
        match target {
            Ok(t) => json!({"path":t.path,"line":t.heading_line}),
            Err(e) => json!({"code":e.code()}),
        }
    }
    let impacts = Index::rename_plan(workspace, from, to).map_err(Failure::io)?;
    let mut lines = vec![format!(
        "Preview only: {from} -> {to}. Changed or unresolved links: {}",
        impacts.len()
    )];
    let mut links = Vec::new();
    for impact in impacts {
        let before = resolution(&impact.before);
        let after = resolution(&impact.after);
        lines.push(format!(
            "{}:{} {}  {before} -> {after}",
            impact.source, impact.line, impact.destination
        ));
        links.push(json!({"path":impact.source,"line":impact.line,"destination":impact.destination,"before":before,"after":after}));
    }
    Ok((json!({"from":from,"to":to,"links":links}), lines))
}

fn exceeds_link_issue_limit(rows: usize, text_bytes: usize) -> bool {
    rows > 100_000 || text_bytes > 16 * 1024 * 1024
}

#[cfg(test)]
#[test]
fn check_links_output_limits() {
    assert!(!exceeds_link_issue_limit(100_000, 16_777_216));
    assert!(exceeds_link_issue_limit(100_001, 16_777_216));
    assert!(exceeds_link_issue_limit(100_000, 16_777_217));
}

fn link_issues<'a>(
    index: &Index,
    documents: impl Iterator<Item = &'a Document>,
    graph: bool,
) -> Result<(Vec<Value>, Vec<String>), Failure> {
    let mut issues = Vec::new();
    let mut lines = Vec::new();
    let mut bytes = 0;
    for document in documents {
        for link in index.links().outgoing(&document.path) {
            let Err(problem) = link.target else { continue };
            bytes += link.source.len() + link.destination.len();
            if exceeds_link_issue_limit(issues.len() + 1, bytes) {
                return Err(Failure::io("link issue result exceeds the output limit"));
            }
            let code = problem.code();
            issues.push(json!({
                "path": link.source, "line": link.line,
                "destination": link.destination, "code": code,
            }));
            lines.push(if graph {
                format!(
                    "  {}:{} -?> {} [{code}]",
                    link.source, link.line, link.destination
                )
            } else {
                format!(
                    "{}:{}: {code}: {}",
                    link.source, link.line, link.destination
                )
            });
        }
    }
    Ok((issues, lines))
}

fn check_links(index: &Index, path: Option<&str>) -> Result<Report, Failure> {
    let mut documents = index
        .documents(Filter::default())
        .filter(|doc| path.is_none_or(|path| doc.path == path))
        .peekable();
    if let Some(path) = path {
        if documents.peek().is_none() {
            return Err(Failure::io(format!("note not found: {path}")));
        }
    }
    let (issues, lines) = link_issues(index, documents, false)?;
    let data = json!({"issues":issues});
    if lines.is_empty() {
        Ok((data, vec!["No unresolved local links.".into()]))
    } else {
        Err(
            Failure::new(4, "failed_check", "unresolved local links".into())
                .with_details(data, lines),
        )
    }
}

fn inspect(index: &Index, command: Command, path: Option<&str>) -> Result<Report, Failure> {
    let document = path
        .map(|path| {
            index
                .documents(Filter::default())
                .find(|doc| doc.path == path)
                .ok_or_else(|| Failure::io(format!("note not found: {path}")))
        })
        .transpose()?;
    let diagnostics: Vec<_> = index
        .diagnostics()
        .iter()
        .filter(|diagnostic| path.is_none_or(|path| diagnostic.path == path))
        .collect();
    let mut lines: Vec<_> = diagnostics
        .iter()
        .map(|diagnostic| {
            let position = diagnostic
                .position
                .map_or_else(String::new, |(line, column)| format!(":{line}:{column}"));
            format!(
                "{}{position}: {}: {}",
                diagnostic.path,
                severity(diagnostic),
                diagnostic.message
            )
        })
        .collect();
    let values: Vec<_> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic_value(diagnostic))
        .collect();
    if matches!(command, Command::Validate) {
        let data = json!({"diagnostics":values});
        if diagnostics.iter().any(|diagnostic| !diagnostic.warning) {
            return Err(
                Failure::new(4, "invalid_document", "validation failed".into())
                    .with_details(data, lines),
            );
        }
        if lines.is_empty() {
            lines.push("No diagnostics.".into());
        }
        return Ok((data, lines));
    }
    let document = document.expect("inspect requires PATH");
    let metadata = document.metadata.as_ref().map_or(Value::Null, |map| {
        Value::Object(
            map.iter()
                .map(|(key, value)| (key.clone(), metadata_value(value)))
                .collect(),
        )
    });
    lines.insert(0, metadata.to_string());
    Ok((
        json!({"path":document.path,"metadata":metadata,"diagnostics":values}),
        lines,
    ))
}

fn severity(diagnostic: &Diagnostic) -> &str {
    if diagnostic.warning {
        "warning"
    } else {
        "error"
    }
}

fn diagnostic_value(diagnostic: &Diagnostic) -> Value {
    let mut value = json!({
        "path":diagnostic.path, "severity":severity(diagnostic),
        "code":diagnostic.code, "message":diagnostic.message,
    });
    if let Some((line, column)) = diagnostic.position {
        value["line"] = json!(line);
        value["column"] = json!(column);
    }
    value
}

fn metadata_value(value: &Metadata) -> Value {
    match value {
        Metadata::Null => Value::Null,
        Metadata::Bool(value) => json!(value),
        Metadata::Integer(value) => json!(value),
        Metadata::Float(value) => json!(value),
        Metadata::String(value) => json!(value),
        Metadata::Sequence(values) => Value::Array(values.iter().map(metadata_value).collect()),
        Metadata::Mapping(values) => Value::Object(
            values
                .iter()
                .map(|(key, value)| (key.clone(), metadata_value(value)))
                .collect(),
        ),
    }
}
