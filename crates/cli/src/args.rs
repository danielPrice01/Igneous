use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use igneous_core::metadata_sort::{Direction, MetadataSort};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Doctor,
    Refresh,
    List,
    Search,
    Grep,
    Graph,
    Tags,
    Duplicates,
    Bibliography,
    ImportBibtex,
    Inspect,
    Related,
    Validate,
    CheckLinks,
    RenamePlan,
    Rename,
    New,
    Tui,
}

const COMMANDS: &[(Command, &str, &str, &str)] = &[
    (
        Command::Doctor,
        "doctor",
        "",
        "Check the selected workspace",
    ),
    (
        Command::Refresh,
        "refresh",
        "",
        "Scan the workspace and count documents",
    ),
    (
        Command::List,
        "list",
        " [FILTER ...] [--sort-by FIELD [--descending]]",
        "List documents (default: path order)",
    ),
    (
        Command::Search,
        "search",
        " QUERY [FILTER ...]",
        "Find notes by fuzzy title or path",
    ),
    (
        Command::Grep,
        "grep",
        " TEXT [FILTER ...]",
        "Find lines containing literal text in notes",
    ),
    (
        Command::Graph,
        "graph",
        " [FILTER ...] [--orphans | --center PATH [--depth N] [--limit N]] [--unresolved]",
        "Show documents and directed links",
    ),
    (Command::Duplicates, "duplicates", "", "Show candidate duplicate notes by DOI, identifier or title"),
    (Command::Bibliography, "bibliography", " [--bibtex]", "Print verified references as Markdown or BibTeX"),
    (Command::ImportBibtex, "import-bibtex", " TEXT", "Decode one literal @misc record as draft metadata"),
    (Command::Tags, "tags", "", "List distinct labels"),
    (
        Command::Inspect,
        "inspect",
        " PATH",
        "Inspect a note's metadata and diagnostics",
    ),
    (
        Command::Related,
        "related",
        " PATH [--weights L,S,B,C]",
        "Rank related notes and show the evidence",
    ),
    (
        Command::Validate,
        "validate",
        " [PATH]",
        "Validate one note or the workspace",
    ),
    (
        Command::Rename,
        "rename",
        " [--] FROM TO",
        "Interactively rename and update simple links with retained backups (macOS/Linux)",
    ),
    (
        Command::RenamePlan,
        "rename-plan",
        " [--] FROM TO",
        "Preview link changes without renaming or editing files",
    ),
    (
        Command::CheckLinks,
        "check-links",
        " [PATH]",
        "Check explicit local Markdown and wiki links",
    ),
    (
        Command::New,
        "new",
        " TEMPLATE [--] PATH",
        "Create a new Markdown note from a configured template",
    ),
    (
        Command::Tui,
        "tui",
        " [FILTER ...] [--sort-by FIELD [--descending]] [--no-color] [--editor EXE] [--nvim-server ADDR]",
        "Browse notes and their graph in a terminal",
    ),
];

const GLOBAL: &str = "Global options (before COMMAND):\n  --workspace DIR  Select an existing root (overrides the configured root)\n  --json           Emit one JSON v1 response (default: human output)\n\nWithout --workspace, use IGNEOUS_CONFIG's workspace, the nearest vault, or the current directory.\n";
const FILTERS: &str = "Filters (repeatable, default: none):\n  --tag-all TAG    Require every supplied label\n  --tag-any TAG    Require at least one supplied label\n  --exclude-tag TAG  Reject documents with any supplied label\n";
const METADATA_FILTERS: &str = "\nMetadata filters (combined with label filters):\n  --year YEAR    Match the exact integer publication year\n  --status STATUS  Match the exact reading status\n  --author AUTHOR  Require an exact author name (repeatable; require all)\n";
const METADATA_SORT: &str = "\nDocument list order (default: ascending path):\n  --sort-by FIELD  Sort by an exact top-level YAML key (default direction: ascending); use --sort-by=FIELD for keys beginning with --\n  --descending  Reverse value order; requires --sort-by\nMissing and null values sort last in either direction. Ties use ascending path.\n";

pub enum Action {
    Help(Option<Command>),
    Version,
    Workspace {
        root: Option<PathBuf>,
        command: Command,
        options: Box<Options>,
    },
}

#[derive(Default)]
pub struct Options {
    /// The command's validated positional path or query, when supplied.
    pub operand: Option<String>,
    pub weights: Option<[u8; 4]>,
    pub template: Option<String>,
    pub destination: Option<String>,
    pub all: Vec<String>,
    pub any: Vec<String>,
    pub exclude: Vec<String>,
    pub year: Option<i64>,
    pub status: Option<String>,
    pub authors: Vec<String>,
    sort_by: Option<String>,
    descending: bool,
    pub orphans: bool,
    pub unresolved: bool,
    pub center: Option<String>,
    pub depth: Option<u32>,
    pub limit: Option<u32>,
    pub no_color: bool,
    pub bibtex: bool,
    pub editor: Option<OsString>,
    pub nvim_server: Option<OsString>,
}

impl Options {
    pub fn metadata_sort(&self) -> Option<MetadataSort<'_>> {
        Some(MetadataSort {
            key: self.sort_by.as_deref()?,
            direction: if self.descending {
                Direction::Descending
            } else {
                Direction::Ascending
            },
        })
    }
}

pub fn help(command: Option<Command>) -> String {
    match command {
        None => {
            let mut text = format!(
                "Usage: igneous [--workspace DIR] [--json] COMMAND\n       igneous --help\n       igneous --version\n\n{GLOBAL}\nCommands:\n"
            );
            for (_, name, _, description) in COMMANDS {
                text.push_str(&format!("  {name:<9} {description}\n"));
            }
            text.push_str("\nUse igneous COMMAND --help for command options.\n");
            text
        }
        Some(command) => {
            let (_, name, arguments, description) = COMMANDS
                .iter()
                .find(|(entry, ..)| *entry == command)
                .expect("all commands have help");
            let mut text = if command == Command::Rename {
                format!("{description}\n\nUsage: igneous [--workspace DIR] {name}{arguments}\n       igneous {name} --help\n\nOnly simple root-level .md names, up to 64 notes and 4 MiB total. FROM must exist and TO must be absent. Review before typing the exact confirmation. Cancel with Enter. No JSON mode. Inspect the reported recovery directory after an interruption. See the CLI contract for limitations.\n")
            } else if command == Command::Tui {
                format!("{description}\n\nUsage: igneous [--workspace DIR] {name}{arguments}\n       igneous {name} --help\n\nRequires a terminal. Does not support --json.\n")
            } else {
                format!("{description}\n\nUsage: igneous [--workspace DIR] [--json] {name}{arguments}\n       igneous {name} --help\n\n{GLOBAL}")
            };
            if command == Command::RenamePlan {
                text.push_str("\nFROM and TO are workspace-relative Markdown paths. Use -- before paths beginning with -. TO must be absent with an existing parent. Lists changed or unresolved links. No apply mode.\n");
            }
            if command == Command::Search {
                text.push_str("\nQUERY is one nonempty Unicode title or path query. Use -- before a QUERY starting with -.\n");
            }
            if command == Command::Grep {
                text.push_str("\nTEXT is one nonempty, case-sensitive Unicode literal. Use -- before TEXT starting with -.\n");
            }
            if command == Command::Bibliography {
                text.push_str("\n--bibtex  Print @misc records instead of Markdown list items\n");
            }
            if command == Command::ImportBibtex {
                text.push_str("\nTEXT is one literal @misc entry (at most 16 KiB). Prints JSON without writing files.\n");
            }
            if command == Command::New {
                text.push_str("\nTEMPLATE names a literal Markdown string under templates in IGNEOUS_CONFIG.\nPATH is a workspace-relative .md path with an existing parent directory.\nUse -- before a PATH starting with -. Existing entries are never replaced.\n");
            }
            if matches!(
                command,
                Command::List | Command::Search | Command::Grep | Command::Graph | Command::Tui
            ) {
                text.push('\n');
                text.push_str(FILTERS);
            }
            if command == Command::Graph {
                text.push_str("\nOptional graph views:\n  --orphans  Only notes without resolved links to or from another workspace note\n  --center PATH  Focus on an exact filtered note path instead of the whole graph\n  --depth N  Positive hop count from center (default: 1)\n  --limit N  Positive node cap including center (default: unlimited)\n  --unresolved  Include unresolved outgoing links separately (default: omitted)\n");
            }
            if supports_metadata_filters(command) {
                text.push_str(METADATA_FILTERS);
            }
            if supports_metadata_sort(command) {
                text.push_str(METADATA_SORT);
            }
            if command == Command::Related {
                text.push_str("\n--weights L,S,B,C  Link, specific tag, broad tag and shared reference weights (0-255 each, default 2,1,1,0)\n");
            }
            if command == Command::Tui {
                text.push_str(
                    "\n--no-color  Use plain text labels and selection markers\n\
                     --editor EXE  Choose a vi-compatible executable (default: nvim)\n\
                     --nvim-server ADDR  Use the explicitly selected existing Neovim instance\n\n\
                    Tab switches list/graph; Enter previews, Esc returns.\n\
                    In preview, r toggles reader formatting and i cycles images or text.\n\
                    Kitty PNG in tmux requires IGNEOUS_KITTY_TMUX=1 and existing passthrough.\n\
                    j/k or Up/Down moves; h/l or Left/Right scrolls graph links.\n\
                     g toggles label grouping in the graph.\n\
                     m opens the directed matrix; arrows or hjkl move.\n\
                     H/J/K/L or PageUp/PageDown move eight cells; +/- zooms, Esc returns.\n\
                     d shows one hop, f narrows by label, x resets, ? opens the label legend.\n\
                     o opens the note; O opens the visible graph link or selected matrix edge.\n\
                     q or Ctrl-C quits.\n",
                );
            }
            if matches!(
                command,
                Command::Inspect | Command::Related | Command::Validate | Command::CheckLinks
            ) {
                text.push_str("\nPATH is a workspace-relative note identifier. Use -- before a PATH starting with -.\n");
                if matches!(command, Command::Validate) {
                    text.push_str("Without PATH, validate all indexed notes.\n");
                }
                if command == Command::CheckLinks {
                    text.push_str("Without PATH, check links from all indexed notes. Exit 4 reports unresolved links.\n");
                }
            }
            text
        }
    }
}

pub fn parse(
    mut argv: impl Iterator<Item = OsString>,
    machine: &mut bool,
) -> Result<Action, String> {
    let mut root = None;
    let (command, name) = loop {
        let argument = argv.next().ok_or("expected a command; use --help")?;
        match argument.to_str() {
            Some("--workspace") if root.is_none() => {
                let path = argv
                    .next()
                    .filter(|path| {
                        !path.is_empty()
                            && !matches!(
                                path.to_str(),
                                Some("--workspace" | "--json" | "--help" | "--version")
                            )
                    })
                    .ok_or("--workspace requires DIR")?;
                root = Some(PathBuf::from(path));
            }
            Some("--json") if !*machine => *machine = true,
            Some("--help" | "--version") => {
                if *machine || root.is_some() || argv.next().is_some() {
                    return Err("use --help or --version by itself".into());
                }
                return Ok(if argument == "--help" {
                    Action::Help(None)
                } else {
                    Action::Version
                });
            }
            Some(name) => {
                break COMMANDS
                    .iter()
                    .find_map(|(command, label, ..)| (*label == name).then_some((*command, *label)))
                    .ok_or_else(|| format!("unknown command or global option: {name}"))?
            }
            None => return Err("command must be Unicode".into()),
        }
    };

    let mut options = Options::default();
    let mut arguments = argv.peekable();
    if arguments.peek().is_some_and(|arg| arg == "--help") {
        arguments.next();
        if *machine || arguments.next().is_some() {
            return Err("command help takes no arguments or --json".into());
        }
        return Ok(Action::Help(Some(command)));
    }
    match command {
        Command::List | Command::Search | Command::Grep | Command::Graph | Command::Tui => {
            if command == Command::Tui && *machine {
                return Err("tui does not support --json".into());
            }
            if matches!(command, Command::Search | Command::Grep) {
                let label = if command == Command::Search {
                    "QUERY"
                } else {
                    "TEXT"
                };
                let first = arguments
                    .next()
                    .ok_or_else(|| format!("{name} requires {label}"))?;
                let explicit = first == "--";
                let query = if explicit {
                    arguments
                        .next()
                        .ok_or_else(|| format!("-- requires {label}"))?
                } else {
                    first
                };
                let query = query
                    .into_string()
                    .map_err(|_| format!("{label} must be Unicode"))?;
                if !explicit && query.starts_with('-') {
                    return Err(format!(
                        "unexpected option; use -- before {label} starting with -"
                    ));
                }
                if query.is_empty() || (command == Command::Search && query.trim().is_empty()) {
                    return Err(format!("{label} must not be empty"));
                }
                options.operand = Some(query);
            }
            while let Some(flag) = arguments.next() {
                let values = match flag.to_str() {
                    Some("--tag-all") => &mut options.all,
                    Some("--tag-any") => &mut options.any,
                    Some("--exclude-tag") => &mut options.exclude,
                    Some(flag @ ("--year" | "--status" | "--author")) => {
                        if !supports_metadata_filters(command) {
                            return Err(format!(
                                "{flag} is only supported by list, search and grep"
                            ));
                        }
                        let value = arguments
                            .next()
                            .and_then(|value| value.into_string().ok())
                            .filter(|value| !value.starts_with("--") && !value.trim().is_empty())
                            .ok_or_else(|| {
                                format!(
                                    "{flag} requires a nonempty Unicode value not starting with --"
                                )
                            })?;
                        match flag {
                            "--year" if options.year.is_none() => {
                                options.year = Some(
                                    value
                                        .parse()
                                        .map_err(|_| "--year requires a signed 64-bit integer")?,
                                );
                            }
                            "--status" if options.status.is_none() => options.status = Some(value),
                            "--author" => {
                                if value.trim() != value {
                                    return Err(
                                        "--author must not have surrounding whitespace".into()
                                    );
                                }
                                options.authors.push(value);
                            }
                            _ => return Err(format!("{flag} may only be supplied once")),
                        }
                        continue;
                    }
                    Some(flag) if flag == "--sort-by" || flag.starts_with("--sort-by=") => {
                        if !supports_metadata_sort(command) {
                            return Err("--sort-by is only supported by list and tui".into());
                        }
                        if options.sort_by.is_some() {
                            return Err("--sort-by may only be supplied once".into());
                        }
                        options.sort_by = Some(match flag.strip_prefix("--sort-by=") {
                            Some(key) => key.to_owned(),
                            None => arguments
                                .next()
                                .and_then(|value| value.into_string().ok())
                                .filter(|value| !value.starts_with("--"))
                                .ok_or("--sort-by requires a Unicode FIELD")?,
                        });
                        continue;
                    }
                    Some("--descending") => {
                        if !supports_metadata_sort(command) {
                            return Err("--descending is only supported by list and tui".into());
                        }
                        if options.descending {
                            return Err("--descending may only be supplied once".into());
                        }
                        options.descending = true;
                        continue;
                    }
                    Some("--orphans") if command == Command::Graph && !options.orphans => {
                        options.orphans = true;
                        continue;
                    }
                    Some("--unresolved") if command == Command::Graph && !options.unresolved => {
                        options.unresolved = true;
                        continue;
                    }
                    Some("--center") if command == Command::Graph && options.center.is_none() => {
                        options.center = Some(
                            arguments
                                .next()
                                .and_then(|v| v.into_string().ok())
                                .filter(|v| !v.is_empty() && !v.starts_with("--"))
                                .ok_or("--center needs a note path not starting with --")?,
                        );
                        continue;
                    }
                    Some(flag @ ("--depth" | "--limit")) if command == Command::Graph => {
                        let option = if flag == "--depth" {
                            &mut options.depth
                        } else {
                            &mut options.limit
                        };
                        if option.is_some() {
                            return Err(format!("{flag} may only be supplied once"));
                        }
                        *option = Some(
                            arguments
                                .next()
                                .and_then(|v| v.to_str()?.parse::<u32>().ok())
                                .filter(|n| *n > 0)
                                .ok_or_else(|| format!("{flag} needs a positive 32-bit integer"))?,
                        );
                        continue;
                    }
                    Some("--no-color") if command == Command::Tui && !options.no_color => {
                        options.no_color = true;
                        continue;
                    }
                    Some(flag @ ("--editor" | "--nvim-server")) if command == Command::Tui => {
                        let option = if flag == "--editor" {
                            &mut options.editor
                        } else {
                            &mut options.nvim_server
                        };
                        if option.is_some() {
                            return Err(format!("{flag} may only be supplied once"));
                        }
                        *option = Some(
                            arguments
                                .next()
                                .filter(|value| !value.is_empty())
                                .ok_or_else(|| format!("{flag} requires a value"))?,
                        );
                        continue;
                    }
                    _ => {
                        return Err(if command == Command::Tui {
                            "invalid tui option; use tui --help".into()
                        } else if command == Command::Graph || supports_metadata_filters(command) {
                            format!("invalid {name} option; use {name} --help")
                        } else {
                            format!("{name} accepts only --tag-all, --tag-any and --exclude-tag")
                        });
                    }
                };
                let tag = arguments
                    .next()
                    .and_then(|tag| tag.into_string().ok())
                    .filter(|tag| !tag.is_empty() && tag.trim() == tag)
                    .ok_or(
                        "filter requires a nonempty Unicode TAG without surrounding whitespace",
                    )?;
                values.push(tag);
            }
            if options.center.is_none() && (options.depth.is_some() || options.limit.is_some()) {
                return Err("--depth and --limit require --center".into());
            }
            if options.orphans && options.center.is_some() {
                return Err("--center conflicts with --orphans".into());
            }
        }
        Command::RenamePlan | Command::Rename => {
            if command == Command::Rename && *machine {
                return Err("rename does not support --json".into());
            }
            let explicit = arguments.peek().is_some_and(|arg| arg == "--");
            if explicit {
                arguments.next();
            }
            for slot in [&mut options.operand, &mut options.destination] {
                let path = arguments
                    .next()
                    .and_then(|arg| arg.into_string().ok())
                    .filter(|arg| explicit || !arg.starts_with('-'))
                    .ok_or("rename requires FROM TO (use -- before a leading hyphen)")?;
                *slot = Some(note_id(Path::new(&path))?);
            }
        }
        Command::New
        | Command::Inspect
        | Command::Related
        | Command::Validate
        | Command::CheckLinks => {
            if command == Command::New {
                options.template = Some(
                    arguments
                        .next()
                        .and_then(|value| value.into_string().ok())
                        .filter(|value| !value.is_empty() && !value.starts_with('-'))
                        .ok_or("new requires a configured TEMPLATE name")?,
                );
            }
            let positional = arguments.next();
            let explicit = positional.as_deref().is_some_and(|arg| arg == "--");
            let positional = if explicit {
                Some(arguments.next().ok_or("-- requires PATH")?)
            } else {
                positional
            };
            if let Some(path) = positional {
                let text = path.to_str().ok_or("PATH must be Unicode")?;
                if !explicit && text.starts_with('-') {
                    return Err("unexpected option; use -- before a PATH starting with -".into());
                }
                options.operand = Some(if command == Command::New {
                    text.to_owned()
                } else {
                    note_id(Path::new(text))?
                });
            } else if !matches!(command, Command::Validate | Command::CheckLinks) {
                return Err(format!("{name} requires PATH"));
            }
            if command == Command::Related {
                if let Some(flag) = arguments.next() {
                    if flag != "--weights" {
                        return Err("expected --weights L,S,B,C".into());
                    }
                    let values = arguments
                        .next()
                        .and_then(|s| s.into_string().ok())
                        .ok_or("missing weights")?;
                    options.weights = Some(
                        values
                            .split(',')
                            .take(5)
                            .map(str::parse::<u8>)
                            .collect::<Result<Vec<_>, _>>()
                            .map_err(|_| "weights must be integers 0-255")?
                            .try_into()
                            .map_err(|_| "expected four weights")?,
                    );
                }
            }
        }
        Command::Bibliography => {
            if arguments.peek().is_some_and(|arg| arg == "--bibtex") {
                arguments.next();
                options.bibtex = true;
            }
        }
        Command::ImportBibtex => {
            options.operand = Some(
                arguments
                    .next()
                    .and_then(|arg| arg.into_string().ok())
                    .ok_or("import-bibtex requires TEXT")?,
            );
        }
        Command::Doctor | Command::Refresh | Command::Tags | Command::Duplicates => {}
    }
    if arguments.next().is_some() {
        return Err("unexpected argument; use COMMAND --help".into());
    }
    if options.descending && options.sort_by.is_none() {
        return Err("--descending requires --sort-by FIELD".into());
    }
    Ok(Action::Workspace {
        root,
        command,
        options: Box::new(options),
    })
}

fn supports_metadata_filters(command: Command) -> bool {
    matches!(command, Command::List | Command::Search | Command::Grep)
}

fn supports_metadata_sort(command: Command) -> bool {
    matches!(command, Command::List | Command::Tui)
}

fn note_id(path: &Path) -> Result<String, String> {
    let invalid =
        || "PATH must identify a workspace-relative note without parent traversal".to_owned();
    let components: Vec<_> = path
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str().ok_or_else(invalid),
            _ => Err(invalid()),
        })
        .collect::<Result<_, _>>()?;
    if components.is_empty() {
        return Err(invalid());
    }
    Ok(components.join("/"))
}
