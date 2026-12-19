# CLI contract

Brackets denote optional arguments; `...` denotes repeatable options. Use
separate argv elements, including for paths containing spaces. The executable
is `igneous`; there are no aliases or implicit TUI. Build from source with
`cargo build --locked -p igneous`.

The grammar lists the implemented commands.

```text
igneous --version
igneous --help
igneous COMMAND --help
igneous [--workspace DIR] [--json] doctor
igneous [--workspace DIR] [--json] refresh
igneous [--workspace DIR] [--json] list [FILTER ...] [--sort-by FIELD [--descending]]
igneous [--workspace DIR] [--json] graph [FILTER ...]
igneous [--workspace DIR] [--json] tags
igneous [--workspace DIR] [--json] duplicates
igneous [--workspace DIR] [--json] inspect PATH
igneous [--workspace DIR] [--json] related PATH
igneous [--workspace DIR] [--json] validate [PATH]
igneous [--workspace DIR] [--json] check-links [PATH]
igneous [--workspace DIR] [--json] search QUERY [FILTER ...]
igneous [--workspace DIR] [--json] grep TEXT [FILTER ...]
igneous [--workspace DIR] [--json] new TEMPLATE [--] PATH
igneous [--workspace DIR] tui [FILTER ...] [--sort-by FIELD [--descending]] [--no-color] [--editor EXE] [--nvim-server ADDR]
```

Help/version are plain text and require no workspace. No arguments prints
usage with exit 2. Explicit `DIR` takes precedence over the root in
[`IGNEOUS_CONFIG`](workspace.md#shared-configuration); otherwise select the
nearest explicitly initialized ancestor, or the current directory when no
marker exists. Configured exclusions apply with either root. Scanning never
creates a marker. Paths supplied as note identifiers are workspace-relative
and cannot escape. Use `--` before a note path starting with a hyphen.

| Command | Success `data` object / behavior |
| --- | --- |
| `doctor` | `checks`: array of `{name,ok,message}` for relevant local capabilities |
| `refresh` | `documents`: integer count after a fresh complete scan; no persistent effect on editor sessions |
| `list` | `documents`: array of `{path,title,tags}` ordered by relative path by default |
| `search` | `documents`: same rows as `list`, ordered by fuzzy title/path relevance |
| `grep` | `matches`: one `{path,line,text}` row per matching line, ordered by bytewise path then one-based line |
| `graph` | `nodes`: array of relative paths; `edges`: array of unique directed `{from,to}` pairs between retained nodes |
| `duplicates` | Read-only workspace scan. Returns `groups` with matching `field`, normalized `value` and candidate `paths`, plus `skipped` paths with unavailable metadata. |
| `tags` | `tags`: array of distinct label strings in bytewise UTF-8 order |
| `inspect` | `path`, `metadata` (object or null), `diagnostics` as in [note format](metadata.md) |
| `related` | `source`: the exact note identifier; `related`: ranked `{path,score,shared_tags,outgoing,incoming}` suggestions |
| `validate` | `diagnostics` for one note or all notes; an empty array is valid |
| `check-links` | `issues` for unresolved local links from one note or all indexed notes |
| `new` | `path`: the new note's workspace-relative path (also printed in human mode) |
| `tui` | Interactive read-only document list, graph and plain Markdown preview; no machine output mode |

`list`, `search`, `grep`, `graph` and `tui` accept `--tag-all TAG`, `--tag-any TAG`, and `--exclude-tag TAG`.
Each takes one exact, case-sensitive label and may repeat. Require every
all-label, at least one any-label if supplied, and no excluded label. Omit all
three to clear filters. Empty result sets are successful. Paths use `/` in
output; deterministic path ordering compares unmodified UTF-8 bytes. List
titles fall back to filename stem.

`list`, `search` and `grep` also accept `--year YEAR`, `--status STATUS`,
and repeatable `--author AUTHOR`. Each option takes one argument; quote
values containing spaces. With `search` or `grep`, put filters after the
query. `--year` and `--status` may each appear once. Values for these
metadata options cannot begin with `--`.
`YEAR` is a signed 64-bit decimal integer and matches an integer `year`
field exactly. `STATUS` is a nonblank string and matches the `status`
field byte-for-byte. `AUTHOR` is a nonempty string without surrounding
whitespace and matches an exact name in the `authors` list. Every supplied
author must appear. Comparison is case-sensitive. All requested metadata
conditions combine with the label filters and the command's search query.
A missing or malformed field does not match a condition on that field.

`list` and `tui` accept `--sort-by FIELD` to order the filtered document
list by an exact, case-sensitive top-level YAML key. Dots are literal and
whitespace is significant; quote a key with spaces. Use `--sort-by=FIELD`
for keys starting with `--` or `--sort-by=` for an empty key. The option
may appear once. Ascending is the default; `--descending` requires
`--sort-by` and reverses present-value order only.

Ascending values compare by type: booleans (false before true), numbers
(integers and floats compared numerically), strings (UTF-8 byte order),
sequences (item by item), then mappings (entry by entry in UTF-8 byte key
order, comparing the key before the value). Nested values use the same order,
with nested null last. If the shorter sequence or mapping is a matching
prefix of the longer one, the shorter sorts first. Missing keys, explicit
null sort fields and unavailable metadata sort last in either direction.
Tied rows always use ascending UTF-8 relative paths. The TUI graph and
matrix retain their own ordering. For example, `igneous --json list --sort-by
year --descending` lists notes from newest year to oldest before notes with
missing or null years, when `year` is numeric.

`search QUERY` matches titles and workspace-relative paths, including
extensions. Pass a query containing spaces as one argument and use `--`
before a query starting with `-`. Surrounding Unicode whitespace is trimmed;
an empty result after trimming is a usage error. Queries and candidates are
lowercased with Unicode rules; internal spaces remain literal, and accents
and normalization forms remain distinct. An exact match outranks a prefix,
then a contiguous substring, then an ordered subsequence. The best title or
path match supplies the rank; at the same quality, titles precede paths.
Remaining ties are sorted by bytewise path. No matches succeeds with an
empty `documents` array. This command does not search note contents.

`grep TEXT` searches note source, including frontmatter, for a case-sensitive
literal substring. Pass a query with spaces as one argument; use `--` before
a query starting with `-`. `TEXT` must be nonempty Unicode. Spaces are
significant, and no regex, case folding or Unicode normalization is applied.
The same line is returned once even if it contains several occurrences.
`text` is the original line without its LF or CRLF terminator. The human
format is `path:line:text`. No matches succeeds with an empty `matches`
array. The command indexes paths and labels, then reads the selected notes
for their current source text. A read failure during the initial index fails
the command even with filters: the unreadable note's labels are unknown.
Each selected note must be readable UTF-8 and at most 8 MiB. More than
100,000 results or more than 16 MiB of combined
result path and text bytes yields an `io` error (exit 3) instead of partial results.

`graph` includes isolated notes. Edges represent resolved explicit links and
are ordered by `from` path then `to` path. Both endpoints must match the
filters. Cycles are represented by their individual edges. In human output,
the graph lists nodes and then edges as `from -> to`.

`related PATH` ranks other notes by two points per resolved explicit link
direction and one per distinct shared exact tag. `outgoing` means the source
links to the suggestion, and `incoming` means the reverse. Shared tags are
sorted by bytewise UTF-8 order. Suggestions sort by descending score and
then ascending bytewise path. An unindexed source is exit 3; an indexed
source with no evidence succeeds with `related: []`. Recommendations do
not become graph edges.

`tui` requires a terminal for both input and output and rejects `--json`.
It starts in the document list. Press Tab to toggle the graph, j/k or the
arrow keys to select a note, and h/l or Left/Right to scroll outgoing
links. In the graph, g toggles grouping by primary label, with unlabeled
notes first and notes within each group ordered by path. Regrouping keeps
the selected note. `?` shows a label legend with counts and the same colors
as the graph. `d` narrows the current graph to the selected note and its
incoming and outgoing one-hop neighbors. `f` retains notes with the selected
note's primary tag. `x` clears these interactive scopes and returns to the
launch-time snapshot, keeping the startup filters.

Press `m` to open the directed adjacency matrix. Rows are sources and
columns are targets. `x` marks a directed link, `.` marks no link, and
brackets mark the focused cell. Move with arrows or h/j/k/l, page eight
cells with H/J/K/L or PageUp/PageDown, and zoom with `+`/`-`. The detail
lines identify the focused endpoints and whether the edge exists. Enter
previews the target, and Esc returns to the graph. Outside the matrix, Enter
previews the selected note. Preview shows up to 16 KiB of source; j/k or
Up/Down scrolls and Esc returns. The graph uses each note's bytewise-lowest
label for its color. Use `--no-color` or a nonempty `NO_COLOR` to keep the
label text without coloring. q and Ctrl-C restore terminal settings and
exit with status 0. On Unix, SIGINT and SIGTERM restore the terminal before
terminating with the original signal. Non-terminal or JSON-mode use exits with status 2;
terminal I/O errors exit with status 3. The list and graph are a launch-time
snapshot; restart to rescan. Preview reads the currently saved source.
Set `IGNEOUS_THEME=light` for darker graph labels on light backgrounds.
The default `dark` and unknown values retain bright labels. Color suppression
takes precedence over either palette.

Press o to open the selected note in an editor. O opens the first visible
outgoing link in the graph or the focused directed edge in the matrix, at
its heading line when the reference has a
unique destination within the target. The link is resolved again before
handoff so stale links do not launch the editor at an old heading line.
If the edge has links to different
headings, select the target note and open the note instead. The TUI restores
the terminal before launching the editor and returns to the same view after
it exits. `--editor EXE` passes an executable name or path as a single
argument; it defaults to `nvim`. The executable must accept vi-style
`+LINE` and `-- PATH` arguments in local mode; no shell is used.
Windows batch wrappers are not supported as editor executables.
`--nvim-server ADDR` sends the request to the named Neovim instance, using
`nvim` or the executable specified by `--editor`, which must be Neovim in
this mode. It preserves existing unsaved edits by opening a new tab when
the current buffer is modified. No server is discovered automatically.

There is no public backlinks command.

## Checking local links

`igneous --workspace notes --json check-links [PATH]` checks outgoing local
Markdown and wiki links in the selected note (or all indexed notes when no
path is supplied). It resolves destinations against the full workspace
using the same rules as the graph. External URLs, images and Markdown
links to non-note attachments are ignored. Wiki links are treated as note
references. Native paths that cannot be represented in the v1 index are
skipped. `validate` continues to check note metadata.

The report is `{"issues":[...]}`. Each issue has the source `path`, a
one-based `line`, the parsed link `destination`, and `code`:
`missing_note`, `missing_heading`, `ambiguous_note`, `ambiguous_heading`,
`invalid_destination`, or `escapes_workspace`. Reports use bytewise source
path followed by link occurrence order. An empty report succeeds. Issues
exit 4 with `failed_check` and the report in `error.details`. An unavailable
source path, incomplete workspace scan, or a report exceeding 100,000 rows
or 16 MiB of combined path and destination bytes returns exit 3 without
partial results. No notes are edited.

## Creating from a template

`igneous --workspace notes new meeting "Team notes.md"` creates a new note from
the exact name `meeting` in the [shared configuration](workspace.md#shared-configuration).
Both arguments are required, with no defaults. Use `new TEMPLATE -- PATH`
when the path starts with `-`. The decoded YAML string is written as UTF-8
without interpolation or frontmatter processing; run `validate PATH` separately.

`PATH` uses `/` separators, has a case-insensitive `.md` extension and must have
an existing parent under the selected workspace. Empty, `.` and `..` path
components, control characters, Windows-reserved filename characters and
device names, and trailing dots or spaces in components are invalid.
Reserved `.git` and `.igneous` components and configured exclusions are
rejected. Creation checks for case variants and canonically equivalent
Unicode spellings of exclusions conservatively,
including on case-sensitive volumes, and checks existing directory aliases
by filesystem identity. Directory symlinks and Windows directory reparse
points are not traversed. Unknown templates and invalid paths return `usage`
(exit 2); missing parents, name conflicts and filesystem failures return `io`
(exit 3).

Creation reserves the destination exclusively, then writes and syncs the
template through the new file's handle. No existing destination, including a
dangling symlink, is replaced. Readers can see the note before the write
finishes. A write or sync failure returns an error; failure or interruption
can leave an empty, partial or complete file at the destination. Igneous
leaves it in place because deleting by name could remove a concurrent
replacement. Inspect the file before deciding whether to retry with a
different name. Creation does not scan or refresh the workspace.

## Machine output v1

A native path that cannot round-trip to a Unicode string has no v1 document
identifier. Skip that entry during discovery and continue indexing representable
paths. Workspace validation reports a warning (`unrepresentable_path`) on its
nearest representable parent, using `.` for the root. Never emit a lossy filename
as a document path; an explicit unrepresentable path argument is a usage error.

Default output is human-readable. With `--json`, every noninteractive command emits one UTF-8 JSON object plus LF on stdout, even on error. No color, prompts or logs on stdout. `schema_version` is integer `1`; consumers reject unsupported versions and tolerate additive fields. `ok:true` carries `data`; `ok:false` carries `error:{code,message,details?}`. `details` is an optional object. Error codes and exit statuses are stable; prose is not. Only `new` creates a source note; existing notes are never modified.

Example invocation: `igneous --workspace "/my notes" --json list --tag-all systems`. Possible response:

```json
{"schema_version":1,"ok":true,"data":{"documents":[{"path":"papers/example.md","title":"Example","tags":["systems"]}]}}
```

| Exit | Meaning | Machine code on error |
| --- | --- | --- |
| 0 | Success | — |
| 1 | Unexpected internal failure | `internal` |
| 2 | Invalid command, option or argument | `usage` |
| 3 | Missing/inaccessible workspace, configuration or requested document; read or creation failed | `io` |
| 4 | Validation errors, unresolved links from `check-links`, or failed doctor check | `invalid_document` / `failed_check` |

For exit 4 the diagnostics or checks array is in `error.details` under its
original key. Warnings alone do not fail validation. `inspect` may succeed on
a readable malformed note so that callers can inspect its diagnostics. Failed
scans or read failures do not produce successful workspace-wide results.
Help and version reject `--json` as a usage error in machine mode.

The verifier compares recursive help to the skill inventory and runs the
documented examples on isolated fixtures.

## Duplicate candidates

`igneous --workspace notes --json duplicates` reads the entire index, with
no command options or operands. A successful scan returns `groups` sorted by
`field` then normalized `value`, each with two or more sorted `paths`, and
`skipped` paths for notes whose metadata could not be decoded. Run `validate`
to diagnose those notes. A file read failure stops the scan with exit 3.

Compare nonblank YAML strings within the same field. Trim and lowercase
`identifier` and `title`, collapsing internal whitespace on titles only.
For `doi`, trim and ASCII-lowercase, remove a leading `doi:` or HTTP(S)
doi.org or dx.doi.org prefix and trim again. Require a `10.` prefix,
numeric registrant and nonempty suffix after the slash with no whitespace.
No lookup or verification occurs. Filename fallbacks never participate.
A note may match several groups, including shared titles across distinct
editions. Inspect the evidence before drawing conclusions. Candidates exit
0 and never trigger edits, merges or deletions.
