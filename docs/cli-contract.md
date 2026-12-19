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
igneous [--workspace DIR] [--json] graph [FILTER ...] [--orphans | --center PATH [--depth N] [--limit N]] [--unresolved]
igneous [--workspace DIR] [--json] tags
igneous [--workspace DIR] [--json] duplicates
igneous [--workspace DIR] [--json] bibliography [--bibtex]
igneous [--workspace DIR] [--json] import-bibtex TEXT
igneous [--workspace DIR] [--json] inspect PATH
igneous [--workspace DIR] [--json] related PATH [--weights L,S,B,C]
igneous [--workspace DIR] [--json] validate [PATH]
igneous [--workspace DIR] [--json] rename-plan [--] FROM TO
igneous [--workspace DIR] rename [--] FROM TO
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
| `bibliography` | Print Markdown references in path order, or BibTeX with `--bibtex`. JSON includes `entries` (lines), `format` and `skipped` paths. |
| `import-bibtex` | Convert one literal BibTeX entry into a JSON draft with `key` and `metadata` on stdout. Ignores workspace selection. |
| `duplicates` | Read-only workspace scan. Returns `groups` with matching `field`, normalized `value` and candidate `paths`, plus `skipped` paths with unavailable metadata. |
| `tags` | `tags`: array of distinct label strings in bytewise UTF-8 order |
| `inspect` | `path`, `metadata` (object or null), `diagnostics` as in [note format](metadata.md) |
| `related` | `source`: the exact note identifier; `related`: ranked `{path,score,shared_tags,outgoing,incoming}` suggestions |
| `validate` | `diagnostics` for one note or all notes; an empty array is valid |
| `rename` | Interactive review and restricted rename with backups. No JSON. |
| `rename-plan` | Preview `from`, `to` and affected or unresolved `links` without editing notes. |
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

`rename-plan [--] FROM TO` simulates a Markdown rename with unchanged
contents, e.g. `igneous --workspace notes --json rename-plan papers/example.md papers/revised.md`.
Both arguments are required workspace-relative note identifiers. Use `--`
before the pair for leading hyphens. The source must be indexed and the
destination must be absent under an existing directory subject to `new` path
rules. The result has `from`, `to` and `links` in original path and source
order. Each row gives original `path`, one-based `line`, parsed `destination`
and `before` / `after` resolutions. A resolution is either `{path,line}`
(null line for a whole note) or `{code}` using the link diagnostic codes.
The preview includes all changed targets and all unresolved references,
even previously ambiguous links. Issues are data on success (exit 0).
Unavailable notes, collisions, scan errors or results above 100,000 rows or
16 MiB of combined source, destination and target strings return exit 3.

This is a read-only simulation of indexed note links. It cannot guarantee a
safe move, reserve paths or apply changes. No files change on interruption.
Re-run after concurrent edits or external renames.

**Interactive rename**. On macOS and Linux with exclusive rename support,
`igneous --workspace notes rename old.md next.md` offers a new review before
writing. Both names are required, with optional `--` before the pair.
Use only with explicit permission. Close editors and stop concurrent writers.
Only basic Unix mode is preserved on replacements. Originals retain their
extended metadata. Avoid this operation where ACLs or extended attributes
must carry over. Review every change and type the exact displayed confirmation.
Any other answer cancels. Success and cancellation exit 0. JSON mode is
rejected (exit 2). Unsupported filesystems, platforms, paths, scan errors,
ambiguous or unsupported edits and detected concurrent changes exit 3.

Use a private workspace with at most 64 indexed, valid UTF-8 notes totaling
at most 4 MiB, all at the root. Names must be ASCII alphanumerics, underscores
or hyphens starting with an alphanumeric, plus lowercase `.md`, at most 128
bytes including extension. Case-only changes are rejected. Notes must be
single-link regular files, owner readable and writable, with no execute,
special or group/other write bits. The workspace must be owner-controlled,
and edited notes must match the recovery directory's owner and group.
Only resolved, indexed links participate. Supported affected references are
simple inline destinations such as `[see](old.md#intro)` and unaliased wiki
links such as `[[old]]`. Up to 256 replacements of destinations of up to
256 bytes are allowed. Changes to headings and unsupported references are
refused. External URLs, images, excluded notes and plain text are outside
the link graph. No automatic edits occur after an external rename.

**Recovery**. The command checks reviewed inputs again, stages replacements,
moves originals to `.igneous-recovery-*`, then publishes each replacement
without overwriting existing paths. Multiple files do not change atomically.
On failure or interruption, stop editing and inspect the recovery directory.
Read `RECOVERY.txt`. Compare each `.bak` original with its independent
`.reviewed` copy and the current paths. Keep any late writes and
concurrent versions separately. Restore missing originals without
overwriting existing paths. A missing backup may mean staging stopped early.
`.next` files are proposals. Check links and review all copies before any
manual cleanup. Backups remain even after success. There is no automatic
rollback or protection against disk failure.

Use `--json graph` to export the directed graph to stdout without modifying
notes. A write failure returns exit 1. The default view includes all matching
nodes. Choose at most one of these optional views.

- `--orphans` selects notes without resolved links to or from **another**
  workspace note before applying label filters. Self-links remain visible.
- `--center PATH` selects an exact retained path (no leading `--`, exit 3 if
  absent). Follow incoming and outgoing links within the filtered graph up
  to `--depth N` hops (default 1). Keep up to `--limit N` nodes including
  the center (default unlimited), nearest first with path-ordered ties.
  Both counts require a center and integers from 1 to 4294967295.
  Output stays path-ordered with all retained directed edges.

Add `--unresolved` to include a separate `unresolved` array of outgoing
`check-links` issues from the visible nodes, or `-?>` lines in text mode.
Resolution uses the complete workspace. Issues here do not fail the export.
The scan safeguards of `check-links` apply to orphan and unresolved views,
and its report limits apply to unresolved rows. Each graph view option
may appear once. For example, run
`igneous --workspace notes --json graph --center papers/example.md --depth 2 --limit 50 --unresolved`.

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

Press r in preview to toggle reader formatting. The shared Markdown parser
identifies headings, metadata fences, code, tables and math. The TUI adds
line markers and optional color, preserving literal code and TeX. It does
not execute or typeset content. Press i to cycle Markdown images and return
to text. Destinations resolve relative to the current note. Local PNGs up
to 1 MiB and 4096 pixels per side can display using Kitty graphics. Other
destinations stay textual. The terminal decodes the PNG. A damaged image
can remain blank. Igneous does not fetch remote assets or follow symlinks.

Direct graphics require `TERM=xterm-kitty`. Inside tmux, explicitly set
`IGNEOUS_KITTY_TMUX=1` only with a Kitty host and existing passthrough.
Igneous never changes passthrough settings. Use `--no-color` or a nonempty
`NO_COLOR` for text only. Terminal detection uses environment hints, so
return to text with r if the host blocks images.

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

Default output is human-readable. With `--json`, every noninteractive command emits one UTF-8 JSON object plus LF on stdout, even on error. No color, prompts or logs on stdout. `schema_version` is integer `1`; consumers reject unsupported versions and tolerate additive fields. `ok:true` carries `data`; `ok:false` carries `error:{code,message,details?}`. `details` is an optional object. Error codes and exit statuses are stable; prose is not. Only `new` and explicitly confirmed `rename` write notes.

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

## Bibliography and BibTeX exchange

`igneous bibliography` prints Markdown list items in workspace path order.
`igneous bibliography --bibtex` prints one `@misc` entry per line with
positional keys `note1`, `note2`, etc. These keys can change after edits.
Both require explicit `citation_verified: true`, an integer year 1–9999,
a title and one or more authors. Optional `doi` and `source_url` map
to BibTeX doi and url. Text must be single-line nonblank strings without
outer whitespace or controls. For unambiguous author separation an author
cannot contain the word “and” in any case. Incomplete or unverified records and rendered lines over 16 KiB
are omitted. JSON reports `format` (markdown or bibtex), `entries` as an
array of formatted strings, and omitted `skipped` paths. No network lookup
or source edits occur. Only mark a record verified after checking every
included field against the source.

`igneous import-bibtex '@misc{lab,title={Study},author={A. Li},year={2025}}'`
takes a single literal Unicode argument up to 16 KiB. The command reads no
file and prints one draft JSON object with `key` and `metadata` to stdout.
With global `--json`, this object is inside the normal success envelope.
The draft carries no verification flag. Review its fields before use.
Only lowercase @misc records with ASCII alphanumeric, hyphen or underscore
keys, unique lowercase braced fields title, author and year, and optional
doi and url are supported. Use exactly “ and ” between authors. Use the
exporter's escapes for TeX special characters, including
`\textbraceleft{}` and `\textbraceright{}` for literal braces. Unsupported fields, macros,
nested braces, duplicate fields and malformed entries fail with exit 2.


### Related papers

Use `igneous --workspace notes --json related paper.md --weights 2,1,0,3`
to ignore broad tags and give each shared reference three points. The four
comma-separated weights (0–255 each) apply to each explicit link direction,
each shared specific tag, each shared broad tag and each shared citation.
Broad tags occur in more than half the indexed notes. Use a YAML
`references` list of exact string identifiers. Whitespace around each
identifier is trimmed. Matching is case-sensitive and ignores duplicates,
blanks, missing fields and nonstrings. Only positive scores appear.
With the flag each row adds `weights`, `broad_tags` (a subset of
`shared_tags`) and `shared_references`. Omitting the flag preserves
the original 2,1,1,0 ranking and output. No graph edges or files change.
