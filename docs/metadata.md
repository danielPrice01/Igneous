# Portable note format

An ordinary UTF-8 Markdown file needs no frontmatter. Recognize YAML only when the first line is exactly `---` (after an optional UTF-8 BOM) and terminate it at the next line exactly `---`. Accept LF and CRLF. A thematic break later in the body cannot open metadata. Missing terminator, invalid UTF-8 or malformed YAML produces a diagnostic; never fix or rewrite a note during indexing.

The framing limit is 64 KiB of original bytes between the fences, excluding
the optional BOM and both fence lines. A closing fence can end at EOF.

Example note, with illustrative local metadata:

```markdown
---
title: "Example"
tags:
  - systems
status: unread
review:
  queue: local
---

# Example
```

The header is one mapping with string keys. The shared core reads
JSON-compatible YAML 1.2 scalars, sequences and mappings and rejects duplicate
keys at any depth. An empty header is an empty mapping. Unknown nested fields
remain available to callers. Integer values must fit signed 64-bit, and
floating-point values are rounded to finite IEEE 754 binary64. Quoted values
retain their string type.
Aliases, anchors, explicit tags and implicit merge keys are unsupported.
Decoding stops at 32 nesting levels or 16,384 parser events. Diagnostics
include a one-based source line and UTF-8 byte column.

| Key | Convention |
| --- | --- |
| `title` | Optional nonempty string; display falls back to the filename stem |
| `tags` | Optional sequence of nonempty strings without surrounding whitespace; absent or empty means unlabeled |

Preserve tag spelling, Unicode and case. Slash-separated labels are ordinary strings: `systems/io` does not implicitly match `systems`. Duplicate labels are a warning and count once for filtering. Never replace a scalar `tags` value with a list on read. Standard relative Markdown links are preferred; an external URL is not a local document edge.

## Research notes

### Reading and review status

Use the optional `status` string to record a reading or review state chosen
by the workspace. For example:

```markdown
---
status: "à relire"
review:
  queue: local
---
```

There is no built-in vocabulary, default or automatic transition. Igneous
does not infer a status when a note is created. Change it by editing the
Markdown frontmatter explicitly. `list`, `search` and `grep` can select it
with `--status "à relire"`. The comparison is exact and case-sensitive:
spaces are significant, and a missing or non-string value does not match.
Use a nonblank status for filtering, and quote values that YAML would
otherwise interpret as another type, such as `"true"`.

### Paper provenance

Copy provenance from the paper or its authoritative record. Omit anything
you cannot verify, including unknown authors and dates; an incomplete
record is valid. Follow the same convention when recording a preprint or
another version: record the source, author order and year for the version
you actually used.

| Key | Optional paper convention |
| --- | --- |
| `authors` | YAML sequence of nonempty author strings in source order, without surrounding whitespace |
| `year` | Integer publication year for the cited version; use `1950`, rather than `"1950"`, for numeric filtering |
| `doi` | Verified DOI string, preferably the bare identifier |
| `source_url` | Verified URL string for the cited version or its authoritative record |
| `citation_verified` | Boolean true only after verifying the title, authors, year and any DOI or source URL. Clear after edits. See [bibliography and BibTeX](cli-contract.md#bibliography-and-bibtex-exchange). |
| `citation` | Verified human-readable citation string |

`list`, `search` and `grep` support `--year YEAR` and repeatable
`--author AUTHOR` (all requested names must match exactly). Fields absent
or of the wrong shape only affect filters that select them. `inspect`
returns decoded values, including legacy values of different YAML types.
`validate` checks ordinary note structure and supported generic fields such
as `title` and `tags`; it does not enforce the research conventions,
verify citations, normalize DOIs or fetch URLs. Research metadata and
other workspace-specific keys remain ordinary YAML.

### Local PDFs

Optionally store one existing local PDF as a workspace-relative string, for
example `pdf: "papers/Example paper.pdf"`. Use forward slashes and a literal
filename. Absolute paths, URLs, traversal components, control characters,
colons, backslashes, leading whitespace and paths longer than 4096 bytes are
unsupported.

In a saved Markdown note, `:IgneousOpenPDF` uses the backend to locate the
workspace and the CLI to read indexed metadata. It checks the buffer against
disk, rejects redirected paths, reserved directories, configured exclusions
and nonportable components, requires a regular file starting with
`%PDF-` and refuses executable PDFs on Unix. Only open trusted files. The
header check cannot establish PDF safety, and the external viewer reopens
the filename after validation. No note or attachment is modified by Igneous.

## Filtering and diagnostics

The Rust index exposes distinct labels in bytewise UTF-8 order. Label filters
can require every selected label, at least one of another set, and no
excluded labels. All three conditions apply together. An empty filter matches
every note. Filtering uses exact strings without normalization or case folding.

`inspect.metadata` is `{}` when frontmatter is absent; it is `null` for invalid or unsupported YAML. With parseable YAML but an invalid recognized field, expose the decoded mapping unchanged, diagnose the field, and exclude that field from derived values. Diagnostics have `path`, `severity` (`warning` or `error`), stable `code`, and descriptive `message`; optional `line` and `column` are 1-based source line and UTF-8 byte column. Report structural or field errors with codes such as `invalid_yaml`, `duplicate_key`, `invalid_tags`; use `duplicate_tag` for repeated labels. Sort diagnostics by path, location (missing last), then code. Readers may continue indexing safe facts such as the relative path even if metadata is unusable.

## Editing notes

Explicit future edits must preserve unrelated header and body bytes, unknown fields, line endings and concurrent changes. Refuse an edit when that guarantee cannot be made; editor label edits must participate in undo. Format conversion, placeholder authors and generated citations are never defaults.

`:IgneousTags JSON_ARRAY` is an explicit, undoable Neovim edit. It replaces
the canonical list in the current saved Markdown note and never saves the
buffer itself. It preserves unrelated source and refuses stale input or
tag forms it cannot edit without discarding comments.
After an edit, a normal Neovim save to the original file also checks the
pre-edit file contents and identity; if they changed, reload the note
before applying tags again.
Saving still uses Neovim's normal write behavior, including options that
intentionally affect file bytes, such as `fixendofline`.
The check runs in `BufWritePre`; it is not atomic with Neovim's write. A
later hook or external process can still change the file between the
check and the write. Igneous does not replace the editor's write pipeline.

Acceptance fixtures: frontmatter absent, empty or unterminated; CRLF/BOM; quoted punctuation and Unicode; nested unknown keys; repeated key versus repeated label; scalar tags; alias or excessive nesting; concurrent replacement during an explicit edit. Verify diagnostics, filter membership and byte-for-byte source preservation separately.
