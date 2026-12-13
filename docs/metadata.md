# Portable note format (Phase 0 proposal)

An ordinary UTF-8 Markdown file needs no frontmatter. Recognize YAML only when the first line is exactly `---` (after an optional UTF-8 BOM) and terminate it at the next line exactly `---`. Accept LF and CRLF. A thematic break later in the body cannot open metadata. Missing terminator, invalid UTF-8 or malformed YAML produces a diagnostic; never fix or rewrite a note during indexing.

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

The header is one mapping with string keys. For portable inspection use JSON-compatible YAML 1.2 scalars, sequences and mappings; reject duplicate keys at any depth. An empty header is an empty mapping. Preserve unknown keys and nested values. Do not construct custom tagged objects, load files, resolve remote URLs or expand aliases. Unsupported YAML constructs receive diagnostics, not silent coercion. Bound parser input, nesting and work; a limit hit produces a diagnostic and leaves the source intact.

| Key | Proposed convention |
| --- | --- |
| `title` | Optional nonempty string; display falls back to the filename stem |
| `tags` | Optional sequence of nonempty strings without surrounding whitespace; absent or empty means unlabeled |
| `authors`, `year` | For papers: ordered list of verified author strings; integer publication year |
| `doi`, `source_url`, `citation` | Optional verified strings; no automatic fetch |
| `status` | Workspace-defined reading state, not inferred from generated content |

Paper conventions are optional; omit unknown values. Preserve tag spelling, Unicode and case. Slash-separated labels are ordinary strings: `systems/io` does not implicitly match `systems`. Duplicate labels are a warning and count once for filtering. Never replace a scalar `tags` value with a list on read. Standard relative Markdown links are preferred; an external URL is not a local document edge.

`inspect.metadata` is `{}` when frontmatter is absent; it is `null` for invalid or unsupported YAML. With parseable YAML but an invalid recognized field, expose the decoded mapping unchanged, diagnose the field, and exclude that field from derived values. Diagnostics have `path`, `severity` (`warning` or `error`), stable `code`, and descriptive `message`; optional `line` and `column` are 1-based source line and UTF-8 byte column. Report structural or field errors with codes such as `invalid_yaml`, `duplicate_key`, `invalid_tags`; use `duplicate_tag` for repeated labels. Sort diagnostics by path, location (missing last), then code. Readers may continue indexing safe facts such as the relative path even if metadata is unusable.

Explicit future edits must preserve unrelated header and body bytes, unknown fields, line endings and concurrent changes. Refuse an edit when that guarantee cannot be made; editor label edits must participate in undo. Format conversion, placeholder authors and generated citations are never defaults.

Acceptance fixtures: frontmatter absent, empty or unterminated; CRLF/BOM; quoted punctuation and Unicode; nested unknown keys; repeated key versus repeated label; scalar tags; alias or excessive nesting; concurrent replacement during an explicit edit. Verify diagnostics, filter membership and byte-for-byte source preservation separately.
