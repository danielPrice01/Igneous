# Phase 2 verification

Phase 2 starts from Phase 1 signoff (`0952d17`). Beads holds execution status
and dependencies. This page records verification evidence.

## Workspace and metadata

The owner approved raising the minimum Rust toolchain to 1.85.0 and adding
the locked filesystem and YAML dependencies. The Neovim minimum is unchanged.

- **B01:** `python3 scripts/verify.py rust B01` exercises explicit and
  configured roots, nearest vault selection, recursive discovery, literal
  exclusions, read-only discovery, concurrent initialization, and symlink
  containment. The initial workspace stubs failed all five behavioral
  tests. Independent review rejected the initial check-then-use solution;
  a directory rename followed by a symlink substitution now checks the
  directory-handle implementation deterministically.
  Review follow-ups cover macOS search-only ancestors, parent traversal in
  note paths and intermediate directory replacement. Windows-only tests
  cover unsupported namespaces and junctions at a descendant, marker and
  replaced root.
- **B02:** `python3 scripts/verify.py rust B02` exercises frontmatter fences
  and framing, nested unknown metadata, encoding and line endings, repeated
  keys, diagnostic positions, unsupported YAML constructs, and resource
  limits. The placeholder decoder failed all four decoding tests before
  implementation. Independent review reproduced raw NUL truncation and
  incorrect byte columns after bare CR; both have passing regressions.
- **B03/B04:** `python3 scripts/verify.py rust B03` and `rust B04` exercise
  canonical `tags`, preservation of invalid fields for inspection, duplicate
  warnings and exact all/any/exclude filters. All three tests failed against
  the initial stubs. Explicit editor label edits are still unavailable.
- **B05:** `python3 scripts/verify.py rust B05` checks portable ordering,
  tag filtering and continued indexing after malformed or oversized inputs.
  Linux-only fixtures cover non-Unicode paths and distinct case spellings.
- **B06:** `python3 scripts/verify.py rust B06` checks background convergence
  across create, modify, atomic save, rename and delete. It also checks
  explicit refresh after a failed traversal. Both tests failed against the
  initial stubs. Independent review and a paused-scan regression verified
  that dropping the watcher neither joins pending I/O nor starts a queued
  refresh. The worker polls and is not yet wired to a frontend.

The full offline verifier passed on macOS arm64 with Neovim 0.10.0 /
Rust 1.85.0 and Neovim 0.12.4 / Rust 1.100.1. On Rust 1.85.0,
`cargo check --offline --locked --workspace --all-targets --target …`
also passed for `x86_64-pc-windows-msvc` and `x86_64-unknown-linux-gnu`.
Those cross-checks do not execute the Windows junction or Linux tests.

## Links, CLI and editor transport

- **C05/C06:** `python3 scripts/verify.py rust C05` and `rust C06` check
  CommonMark and wiki links, heading targets, ambiguous or missing
  destinations, escaping paths, self-links, cycles, and rebuilding backlinks.
  Review follow-ups indexed heading lookups and added fixtures for
  decomposed Unicode, encoded paths, directory targets and escaped transclusion.
- **F01/G04 Phase 2:** `python3 scripts/verify.py rust F01` and `rust G04`
  check CLI stdout framing, exit statuses, label filtering, metadata, source
  preservation and fresh reads after an atomic save. A drift check compares
  the skill inventory to recursive executable help and runs its examples.
- **Private backend:** `python3 scripts/verify.py backend` exercises
  `:IgneousRefresh`, editing after a failed backend start, malformed replies,
  timeout and teardown. The Rust suite also tests split and coalesced frames,
  version mismatch, limits, cancellation, shutdown, and partial EOF.
  Independent review found that Neovim's subprocess timeout could leave
  refresh blocked when a child ignored termination. The editor now owns the
  deadline and releases the refresh slot even if the child has not exited.

The approved `pulldown-cmark` 0.13.6 and `serde_json` 1.0.157 pins are in the
integrated Cargo lockfile. The complete local verifier and all four selectors
above passed on both macOS toolchain lanes. `python3 scripts/verify.py owner`
also passed with the pinned owner fixtures on Neovim 0.12.4. Cross-compilation of all Rust
targets passed for Windows MSVC and Linux GNU at Rust 1.85.0.
Native Windows/Linux and hosted matrix checks are still pending.

Hosted candidate `63c0d32ec3c28df632bc1044067bc2ad04086749`
([run 49420337652](https://github.com/danielPrice01/Igneous/actions/runs/49420337652)):
both Ubuntu lanes and minimum macOS passed. Both Windows lanes failed in the
skill-inventory test because it required LF in checked-out Markdown. Current
macOS passed the main verifier but the disabled Igneous control in the pinned
Tree-sitter fixture did not observe the asynchronously parsed inline highlight
on its first redraw. The follow-up exercises both CRLF and LF for skill
inventory/examples and waits for the same required highlight in the fixture.
The follow-up candidate still needs hosted verification.

Independent skill verification compared the full CLI inventory with
recursive help, ran the documented examples, and checked the Neovim command
and defaults on both supported macOS lanes.
