# Proposed CLI contract (no executable in Phase 0)

`igneous` is a candidate name. The following grammar is for implementation and review, not an installed command reference. Brackets denote optional arguments; `...` denotes repeatable options. No implicit TUI or aliases. Use separate argv elements, including for paths containing spaces.

```text
igneous --version
igneous --help
igneous COMMAND --help
igneous [--workspace DIR] [--json] doctor
igneous [--workspace DIR] [--json] refresh
igneous [--workspace DIR] [--json] list [FILTER ...]
igneous [--workspace DIR] [--json] tags
igneous [--workspace DIR] [--json] inspect PATH
igneous [--workspace DIR] [--json] validate [PATH]
igneous [--workspace DIR] [--json] search QUERY [FILTER ...]
igneous [--workspace DIR] [--json] grep TEXT [FILTER ...]
igneous [--workspace DIR] [--json] graph [FILTER ...]
igneous [--workspace DIR] tui
```

Help/version are plain text and require no workspace. No arguments prints usage with exit 2. Explicit `DIR` takes precedence; otherwise use the configured root for this directory, then the nearest explicitly initialized ancestor, then the current directory. Do not create a marker by scanning. Vault initialization and its marker format require a separate write contract before implementation. Paths supplied as note identifiers are workspace-relative and cannot escape. Support `--` before positionals starting with a hyphen.

| Command | Success `data` object / behavior |
| --- | --- |
| `doctor` | `checks`: array of `{name,ok,message}` for relevant local capabilities |
| `refresh` | `documents`: integer count after a fresh complete scan; no persistent effect on editor sessions |
| `list` | `documents`: array of `{path,title,tags}` ordered by relative path |
| `tags` | `tags`: array of distinct label strings in bytewise UTF-8 order |
| `inspect` | `path`, `metadata` (object or null), `diagnostics` as in [note format](metadata.md) |
| `validate` | `diagnostics` for one note or all notes; an empty array is valid |
| `search` | `documents`: same rows as list, fuzzy title/path matches in descending relevance then path order |
| `grep` | `matches`: array of `{path,line,text}` for case-sensitive literal substrings; one row per matching source line, ordered by path then 1-based line |
| `graph` | `nodes`: array of relative paths; `edges`: array of `{from,to}` unique resolved directed document pairs between retained nodes, sorted by `from`, then `to` |
| `tui` | Interactive terminal browsing, requires a terminal; no machine output mode |

Filters are `--tag-all TAG`, `--tag-any TAG`, `--exclude-tag TAG`; each takes one exact label and may repeat. Require every all-label, at least one any-label if supplied, and no excluded label. Omit all three to clear filters. Queries and grep text must be nonempty. Empty result sets are successful. Paths use `/` in output; deterministic path ordering compares unmodified UTF-8 bytes. List titles fall back to filename stem. Additional agent operations such as duplicate detection require their feature contracts before exposure.

## Machine output v1

A native path that cannot round-trip to a Unicode string has no v1 document
identifier. Skip that entry during discovery and continue indexing representable
paths. Workspace validation reports a warning (`unrepresentable_path`) on its
nearest representable parent, using `.` for the root. Never emit a lossy filename
as a document path; an explicit unrepresentable path argument is a usage error.

Default output is human-readable. With `--json`, every noninteractive command emits one UTF-8 JSON object plus LF on stdout, even on error. No color, prompts or logs on stdout. `schema_version` is integer `1`; consumers reject unsupported versions and tolerate additive fields. `ok:true` carries `data`; `ok:false` carries `error:{code,message,details?}`. `details` is an optional object. Error codes and exit statuses are stable; prose is not. No command above modifies source notes.

Example proposed argv: `igneous --workspace "/my notes" --json list --tag-all systems`. Possible response:

```json
{"schema_version":1,"ok":true,"data":{"documents":[{"path":"papers/example.md","title":"Example","tags":["systems"]}]}}
```

| Exit | Meaning | Machine code on error |
| --- | --- | --- |
| 0 | Success | — |
| 1 | Unexpected internal failure | `internal` |
| 2 | Invalid command, option or argument | `usage` |
| 3 | Missing/inaccessible workspace or requested document; read failed | `io` |
| 4 | Validation errors or failed doctor check | `invalid_document` / `failed_check` |

For exit 4 put the complete diagnostics or checks array in `error.details` under its original key. Warnings alone do not fail validation. `inspect` may succeed on a readable malformed note so that callers can inspect its diagnostics. Interactive launch/help/version reject `--json` as a usage error in machine mode.

Future acceptance: compare recursive help to the implemented skill inventory; run examples on isolated read-only fixtures, checking stdout framing, exit statuses, missing notes, malformed YAML, label combinations, empty results and identical source bytes before/after. Search, graph browsing and TUI availability follow their feature phases; listing a grammar here does not enable it.
