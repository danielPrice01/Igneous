# Workspace discovery and vaults

A directory can be used as a workspace without initialization. The shared core
receives a starting directory and optional explicit and configured roots. An
explicit root wins, followed by the configured root supplied by the caller.
Otherwise the nearest marked ancestor wins, including the starting directory,
or the starting directory is used as a fallback. Relative override paths are
resolved from the starting directory. Ambiguous Windows drive-relative or
drive-rooted overrides are rejected. The selected root must exist, be a
directory and canonicalize successfully.
On Windows, the current implementation requires a local drive path. UNC and
device namespace roots are rejected before discovery or initialization.

A vault is marked by a directory named `.igneous` directly under the root. The
directory's existence is the marker; the core does not read or create contents
inside it. An explicit initialization creates that directory as a single
filesystem operation. An existing real marker directory makes initialization
idempotent. A file or symlink at the marker path is a conflict; initialization
never replaces it. Reads never create the marker or other content. No public
CLI command for initialization is available yet.

Discovery finds regular files with an ASCII case-insensitive `.md` extension
recursively, omitting symlinks, `.git` and `.igneous` entries (including case
variants), and caller-supplied exclusions. Exclusions are literal
workspace-relative paths; matching a directory prunes its descendants. They
do not use globs or a separate ignore-file format. Nested vaults participate
in a parent scan unless explicitly excluded. Results are workspace-relative
native paths, sorted deterministically. Traversal errors fail the scan instead
of silently returning a partial result. This is discovery, not a guarantee of
a stable snapshot: callers recheck containment before opening results.

The core opens every component of a canonical root without following
symlinks, then opens descendants one component at a time relative to that
handle. Directory iteration and marker creation use the opened directory.
A concurrent rename can move the opened directory, but substituting a
symlink at its old path cannot redirect those operations through the link.

## In-memory index and refresh

The shared Rust core builds a disposable snapshot. It reads notes up to 8 MiB
through the selected root without following symlinks. Notes with malformed
metadata, failed reads or excessive size still have a path and filename-based
title; diagnostics explain why metadata is unavailable. Entries without a
Unicode path are skipped and reported on their nearest representable parent.
Results use slash-separated identifiers in bytewise UTF-8 order. No index
files or caches are written.

The core also offers an opt-in polling worker. The caller selects how long
to wait between full scans; this interval is not a detection deadline.
An explicit refresh requests the same scan immediately. A failed traversal
keeps the previous snapshot and exposes the error; later scans can recover.
Creates, edits, atomic replacements, renames and deletes are reflected after
reconciliation. Changes that occur and disappear between scans may never
appear. Stopping the worker does not wait for filesystem I/O already in
progress, and that scan cannot publish after the watcher is dropped.
The CLI creates a fresh snapshot for each invocation. `:IgneousRefresh`
starts a live index on first use and requests a fresh scan on subsequent
calls. With an older backend that does not support watching, it still
works as a one-shot scan.
