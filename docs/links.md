# Phase 2 link resolution

The index derives directed links from Markdown bodies. YAML values, code
blocks, inline code, images and raw HTML do not create document links.
Parse CommonMark inline and reference links and the wiki forms `[[note]]`,
`[[note#heading]]` and `[[note|label]]`. This contract does not include
transclusion.

Resolve relative Markdown destinations from the source note's directory.
Decode percent escapes after separating the optional fragment; encoded
separators cannot introduce new path components. Ignore external URLs and
skip known non-Markdown attachments. Reject absolute paths and paths that
would escape the workspace. Resolve case exactly against indexed paths
without opening arbitrary destinations. A wiki reference containing a
directory uses a source-relative path. A bare wiki reference tries the
source directory first, then requires a unique filename stem elsewhere
in the workspace. Wiki links may omit `.md`.

For Markdown fragments, prefer explicit heading IDs and otherwise use
deterministic slugs from the rendered heading text: Unicode lowercase,
retain letters, digits, combining marks, `_` and `-`, replace whitespace
runs with `-`, and drop other punctuation. Use ascending suffixes (`-1`,
`-2`, …) to disambiguate repeated generated slugs in document order. For
wiki fragments, also accept an exact heading text when it has a unique match.
Return the target heading's source line for navigation. Report missing or
ambiguous note and heading targets separately; do not choose an arbitrary
match.

Backlinks are the sorted, distinct source paths of resolved explicit links
to a note. Count repeated links once at the document level. Include resolved
self-links; do not recurse through cycles or turn unresolved links into
edges. Rebuild the reverse index with the workspace snapshot so renamed or
deleted sources cannot leave stale entries.

The resolver and backlinks are exposed by the Rust shared core. The Phase 2
CLI does not query relationships.

Acceptance fixtures must cover inline and reference links, wiki aliases,
spaces and percent encoding, Unicode and repeated headings, code and image
exclusions, root escape, duplicate stems, missing targets, self-links,
cycles, and clean rebuild after an external edit.
