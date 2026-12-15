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
  the initial stubs. The completion follow-up adds explicit `:IgneousTags`.
  The `tags` selector checks the command, one-step undo, BOM and CRLF byte
  preservation, invalid input, stale disk/buffer edits, and a no-op.
- **B05:** `python3 scripts/verify.py rust B05` checks portable ordering,
  tag filtering and continued indexing after malformed or oversized inputs.
  Linux-only fixtures cover non-Unicode paths and distinct case spellings.
- **B06:** `python3 scripts/verify.py rust B06` checks background convergence
  across create, modify, atomic save, rename and delete. It also checks
  explicit refresh after a failed traversal. Both tests failed against the
  initial stubs. Independent review and a paused-scan regression verified
  that dropping the watcher neither joins pending I/O nor starts a queued
  refresh. The completion follow-up connects the polling worker to the
  Neovim workspace backend after the first explicit refresh.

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
Hosted candidate `63c0d32ec3c28df632bc1044067bc2ad04086749`
([run 49420337652](https://github.com/danielPrice01/Igneous/actions/runs/49420337652)):
both Ubuntu lanes and minimum macOS passed. Both Windows lanes failed in the
skill-inventory test because it required LF in checked-out Markdown. Current
macOS passed the main verifier but the disabled Igneous control in the pinned
Tree-sitter fixture did not observe the asynchronously parsed inline highlight
on its first redraw. The follow-up exercises both CRLF and LF for skill
inventory/examples and waits for the same required highlight in the fixture.

The follow-up, `fcc71a9e7ab3252b41df80be310b4e604368fde4`, passed all six
native minimum/current jobs on Windows, Ubuntu and macOS in
[run 49422409717](https://github.com/danielPrice01/Igneous/actions/runs/49422409717).
The current macOS job also passed the pinned owner-plugin suite.

Independent skill verification compared the full CLI inventory with
recursive help, ran the documented examples, and checked the Neovim command
and defaults on both supported macOS lanes.

The completion follow-up adds a persistent Neovim index and checks that
real Neo-tree and Oil operations update exact path membership after
creation, rename and deletion. Both plugin load orders and the combined
stack passed with the pinned fixtures on macOS. The final integrated
candidate still needs hosted verification.
The Phase 2 follow-up adds `python3 scripts/verify.py parity` for the
architecture's same-workspace core, CLI and backend check. It passed locally
on Rust 1.85.0 and 1.100.1.

Review follow-ups covered inserting first tags into existing frontmatter,
and ordinary and forced saves after a same-mtime file replacement. The
backend follow-up covers cancelled refresh publication, recovery alongside
an unreadable note, background crash and timeout reporting, and graceful
process shutdown. The full offline verifier passed with Neovim 0.10.0 /
Rust 1.85.0 and Neovim 0.12.4 / Rust 1.100.1 on macOS; the pinned owner
suite passed on the latter lane. Phase signoff additionally requires the
hosted matrix and independent verification of the integrated candidate.

Hosted run [49472476594](https://github.com/danielPrice01/Igneous/actions/runs/49472476594)
tested `3e115a03e750c49886d8b7a7ae1745d937faa7dd`: both macOS lanes
and minimum Ubuntu passed. Both Windows fixtures assumed an empty buffer
defaulted to LF; the fixture now explicitly sets the convention it tests.
Current Ubuntu observed a transient snapshot from a non-atomic test setup
write before the atomic-save assertion; the fixture now uses atomic
replacement for both updates.

The tag save guard rejects a file that is already stale when `BufWritePre`
runs. An independent probe reproduced a later write hook replacing the
file after that check, which the editor's native save can still overwrite.
The owner approved retaining native `:write` with this limitation. It does
not guarantee atomic compare-and-write. See [the metadata contract](metadata.md).

Hosted run [49473244154](https://github.com/danielPrice01/Igneous/actions/runs/49473244154)
verified `e5899b02c62127dc4f5b7a60871af9054e63892d`: both Ubuntu and macOS
lanes passed. Windows current exposed that setting the file format after
opening an empty buffer makes it modified; the test now selects its default
before opening the fixture. Windows minimum lost an embedded Neovim channel
and then failed to start Cargo with `0xC0000142` (DLL initialization failure).
The attached-UI fixture now asks children to exit cleanly, with the
existing forced stop as a fallback.

Hosted run [49474218503](https://github.com/danielPrice01/Igneous/actions/runs/49474218503)
tested `47a14db5efb3ab2f343787a7cb9f14202f272f37`: both Windows lanes,
both Ubuntu lanes and minimum macOS passed. Current macOS passed the main
verifier; its representative owner fixture failed comparing option values
across buffer switches. The follow-up verifies Lualine and Bufferline
ownership after those switches and compares exact values across teardown.

## Phase 2 signoff

[Hosted run 49475092430](https://github.com/danielPrice01/Igneous/actions/runs/49475092430)
passed all six minimum/current jobs on Ubuntu, macOS, and Windows for
`aa0f2068797fc03b48e4af34e5cba032af768a84` on `phase-2-workspace`.
The current macOS job also passed the pinned owner-plugin suite.
Independent skill verification matched recursive CLI help, ran the
documented examples, checked the Neovim commands and defaults, and
confirmed the owner-approved native save preflight limitation.
This is the Phase 2 baseline for Phase 3.
