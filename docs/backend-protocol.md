# Backend wire contract: v1

`igneous-backend` is a private subprocess for Neovim integration. The editor
starts it for `:IgneousRefresh`. It stays active to watch that workspace
until the editor switches roots, stops the backend or exits. The command
starts root discovery at the working directory unless given an explicit path.
Rendering does not start the subprocess. With a version 1 backend that
does not advertise `workspace/watch`, the editor uses one-shot refreshes.

Private child process, binary stdin/stdout pipes, stderr for logs. Each frame is **one UTF-8 JSON object followed by one LF byte**; no BOM, blank lines, batches or pretty printing. Embedded newlines in strings must be JSON-escaped. The maximum is 1,048,576 bytes per object, excluding LF, in either direction. Split a byte stream at LF before decoding (a pipe read can bisect a code point or contain several frames). Enforce the bound while accumulating. This is a JSON-RPC 2.0 profile; its framing and application version are separate from `jsonrpc`.

Only the client sends requests. Every request has `jsonrpc:"2.0"`, an integer `id` (1 through 2,147,483,647, strictly increasing per connection), a string `method`, and object `params`. Notifications omit `id`. A reply echoes `id` and contains exactly one of `result` or `error`; responses may arrive out of order. Unknown extra object fields may be ignored; unknown methods may not be treated as successes.

## Handshake and lifecycle

Example transcript, one frame per line, alternating client and server:

```jsonl
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"versions":[1],"root":"/notes"}}
{"jsonrpc":"2.0","id":1,"result":{"version":1,"methods":["shutdown","workspace/completeHeading","workspace/completeLink","workspace/followLink","workspace/graph","workspace/refresh","workspace/watch"]}}
{"jsonrpc":"2.0","id":2,"method":"workspace/refresh","params":{}}
{"jsonrpc":"2.0","id":2,"result":{"documents":12}}
{"jsonrpc":"2.0","id":3,"method":"shutdown","params":{}}
{"jsonrpc":"2.0","id":3,"result":null}
```

`initialize` is the first and only handshake. `versions` is a nonempty array of integer application versions; select the highest common version. `root` is an existing absolute native directory path (on Windows, for example, JSON `"C:\\Notes"`). Return supported post-handshake request methods. An unsupported version returns `-32001` with `data.supported:[1]`, then exits. Invalid root returns `-32003`, then exits. The client waits for success before sending workspace calls. Out-of-state requests get `-32002`. Further workspace methods require documented schemas before advertisement.

The optional boolean `discover` treats `root` as the starting directory
when true and as an explicit root when false. Omission preserves explicit
selection and the original response shape. If the flag is supplied, the
response adds `root`, the resolved absolute directory. The backend applies
the same `IGNEOUS_CONFIG` validation and exclusions as the CLI and TUI.
Configuration errors return `-32003` and terminate initialization. An
editor may query the root without scanning by initializing a short-lived
session and shutting it down.

`workspace/refresh` atomically replaces the session's in-memory snapshot after a successful scan and returns its nonnegative integer document count. Serialize scans and publication per workspace: a later refresh cannot start its scan until the preceding refresh has published, failed or been cancelled. Reconcile watcher events received during a scan before declaring the workspace up to date. Test with a changed note and a second refresh while the first scan is paused; the final snapshot must contain the change. Content diagnostics are not transport failures.

Cancelling an active scan prevents publication; a filesystem operation in
progress may still finish before the next queued scan begins.

`workspace/watch`, when advertised by `initialize`, starts a polling index
on first request and reads its latest snapshot on subsequent requests.
Pass `{}` or `{"paths":["relative/note.md"]}` with up to 16 nonempty
workspace-relative Unicode identifiers of at most 4,096 UTF-8 bytes each.
The result is `{documents,revision,stale}` with `contains` added for
nonempty path queries, in the same order as the request. `documents` is a
nonnegative count. `revision` starts at 1 and advances when indexed facts
change; edits that leave those facts unchanged do not advance it. `stale`
reports a failed scan while retaining the last successful snapshot. The
worker waits 500 ms between full scans; this is an idle interval and not
a detection deadline. No unsolicited messages are sent to the editor.

`workspace/graph`, when advertised, accepts `{}` or an object with optional
`all`, `any`, and `exclude` arrays of exact label strings, and returns
`{nodes:[path,...],edges:[{from,to},...]}` for the most recent committed
workspace snapshot. It does not scan or modify files. With no snapshot yet,
it returns `-32002`; an oversized result returns `-32005`. Paths are exact
workspace-relative identifiers. Nodes include isolated notes and are sorted
by bytewise UTF-8 path. Edges are distinct directed pairs, sorted by source
then target, for resolved explicit links only.
Filtering requires every label in `all`, at least one in a nonempty `any`,
and none in `exclude`. Keep an edge only if both endpoints match. Omitted
or empty arrays impose no restriction; a graph with no matches has empty
node and edge arrays. Unsupported fields or invalid arrays return `-32602`.

If `initialize` advertises `capabilities.graph_labels: true`, the graph
request also accepts an optional boolean `include_labels`. When true,
`labels` maps each retained labeled path to its first tag in bytewise UTF-8
order. Unlabeled paths are omitted. Omitting the flag or passing false
preserves the original response with no `labels` field.

If `initialize` advertises `capabilities.graph_center: true`, the optional
`center` string selects a local graph by exact workspace-relative path.
Apply label filters first, then keep the center and its incoming and
outgoing one-hop neighbors, including all explicit edges among those notes.
An isolated center is a one-node graph. Return `-32006` if the path is not
in the filtered snapshot, or `-32602` for an empty or non-string center.

`workspace/followLink`, when advertised, accepts
`{"source":"relative/note.md","line":1,"column":0}`. The source is an exact
workspace-relative path of at most 4,096 UTF-8 bytes. Lines are positive
integers; columns are zero-based UTF-8 byte offsets, excluding an initial BOM.
Invalid parameters return `-32602`. The worker uses current workspace
membership and bounded fresh reads. The result is `null` for no local
link at the position, or `{"problem":CODE}` for an unresolved link. Codes
are `invalid_destination`, `escapes_workspace`, `missing_note`,
`ambiguous_note`, `missing_heading`, and `ambiguous_heading`.
A resolved link returns `{path,heading_line,source_text,target_text}`.
`heading_line` is one-based, or `null` for a link without a heading;
`target_text` is present as a string only for a heading in another note and
otherwise is `null`. The exact texts are from the reads used to calculate
positions, including any BOM and line endings. If they cannot fit the
response frame, return `-32005`; do not return unchecked positions.
Unreadable notes and notes with unsupported encodings or mixed line endings
return `-32003`. Source and checked target text must use uniform LF or CRLF.

`workspace/completeLink`, when advertised, accepts
`{"source":"relative/note.md","query":"partial title or path"}`. Both values
are strings of at most 4,096 UTF-8 bytes, and the source must be nonempty.
Invalid parameters return `-32602`; an unindexed source returns `-32006`.
The worker scans current workspace membership and returns
`{items:[{path,title,destination},...]}` with at most 64 indexed notes.
Display titles are capped at 160 Unicode characters.
An empty query orders candidates by path; a nonempty query uses fuzzy
title/path ranking. `destination` is an explicit, percent-escaped
source-relative path for use in a Markdown or wiki link. No match returns
an empty list. The call does not change the live workspace snapshot.

`workspace/completeHeading`, when advertised, accepts
`{"source":"relative/note.md","target":"linked.md","query":"partial-id","wiki":false}`.
Strings are bounded to 4,096 UTF-8 bytes. `target` is the literal local link
destination before `#`, or an empty string for the source note. `wiki`
selects wiki rather than Markdown target resolution. Invalid parameters
return `-32602`; a missing or ambiguous target returns `-32006`. Return
`{items:[{path,title,destination},...]}` with at most 64 resolvable
heading IDs, in source order, from a fresh target read. Ambiguous IDs and
IDs that cannot be linked are omitted. Filter by a case-insensitive ID
substring; query spaces can match hyphens. `title` is the ID shown in
the menu and `destination` is its percent-escaped fragment, without `#`.
A missing match returns an empty list. Unreadable targets return `-32003`.
This request does not change the live workspace snapshot.

`workspace/pick` accepts a `kind`: `documents` (optional `query`,
exact `tag`, and `sort: {key, descending?}`), `grep` (nonempty literal `query`), `labels` (no other
arguments), `backlinks` or `related` (exact indexed `source`). Strings
are limited to 4,096 UTF-8 bytes. Work runs on the bounded backend worker
queue against the selected workspace without mutating its live snapshot.
Document sorting uses the exact top-level key and defaults to ascending
when requested. The result is `{items,truncated}` in shared core order, with at most 128
rows. Document rows are `{path,title}`, grep rows `{path,line,text}`,
label rows `{tag}`, backlink rows `{path}`, and related rows
`{path,score,shared_tags,incoming,outgoing}`. Unknown sources return
`-32006`, invalid parameters `-32602`, and oversized responses `-32005`.

`shutdown` stops acceptance of work, cancels outstanding requests, sends their terminal replies before its own reply, flushes and exits. On stdin EOF terminate without waiting for more data. On disconnect, the client fails pending requests, discards partial frames and never matches an old reply against a restarted child.

Cancellation is a notification; for example:

```json
{"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":2}}
```

No acknowledgement. Unknown/completed IDs are ignored. If work has already committed, return its normal reply; otherwise stop work, discard unpublished results and reply once on the original ID with `-32800`. A client deadline releases UI waiters and sends cancellation; late replies cannot update that UI. Limit outstanding work to 64 requests per connection; excess workspace calls receive `-32004` without queueing. Always allow shutdown and cancellation through.

## Errors

```json
{"jsonrpc":"2.0","id":2,"error":{"code":-32602,"message":"Expected empty params"}}
```

`error.code` is an integer, `message` human-readable, `data` optional structured details. Use `-32600` for invalid envelopes, `-32601` unknown method, `-32602` invalid parameters, `-32603` internal failure and `-32003` workspace I/O. Use `-32005` when a result cannot fit one frame. Notifications never receive replies. To avoid ambiguous correlation, duplicate/out-of-order request IDs are fatal. For an invalid envelope without a usable ID, respond with `id:null` and close; for fatal framing, invalid UTF-8/JSON, or an oversized frame, close immediately and log to stderr. An unterminated frame at EOF never executes. A client receiving invalid server output aborts the session.

Conformance fixtures must cover byte-by-byte and coalesced frames, exact and excessive byte lengths, unsupported versions, out-of-order completion, cancel/finish races, duplicate IDs, shutdown with work in flight, timeouts, EOF midway through a frame, and restart with ID reuse in the new session.
