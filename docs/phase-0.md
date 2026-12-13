# Phase 0 status ledger

`AGENTS.md` defines requirements. This ledger records what has happened. A planned
test, an installed tool, a configured CI job and a passing run are different kinds
of evidence.

| Work item | Accountable agent | Acceptance and verification | Status |
| --- | --- | --- | --- |
| Repository baseline | Repository exploration | Inventory tracked and supplied files, available tools and executable checks | Inspected `3a90f65`: only `README.md` tracked; supplied policy and bootstrap skill untracked. No existing suite to run. |
| Architecture and interfaces | Architecture and interface owner | Define storage/ownership boundaries, framing, errors, version negotiation, CLI and frontmatter before implementation | `docs/{architecture,backend-protocol,cli-contract,metadata}.md` integrated. Author parsed eight example protocol frames and checked correlation, CLI argv/result, metadata example and relative links. No transport or command implemented. |
| Verification and CI | Verification infrastructure owner | One offline local entry point; reproducible provisioned matrix; isolated fixtures and useful failure exits | `scripts/verify.py`, `tests/`, `.github/workflows/verify.yml` and `docs/verification.md` integrated. Three malformed contract-document examples failed as intended; `python3 scripts/verify.py contracts` covers the corrected examples. The verifier's new selector first failed `infra` because it was absent from help. Rust usage-status test first failed `rust` with `expected usage exit 2, got 0`; the integrated `ExitCode` probe passes on the current lane. |
| Implementation sequence and ownership | Planning and ledger owner | One row for every backlog ID; named owner, dependencies, acceptance, test plan, implementation/coverage state and blockers | `docs/implementation-plan.md` and `docs/features.md` integrated. All 70 IDs/priorities match the specification. Staged closure rules cover G03/G04/G05/F01. E09/E10 require separate approval. |
| Ledger integrity | Primary orchestrator | Reject missing, duplicate or misprioritized IDs, unassigned owners, broken prerequisites and contradictory gate status | Red: `python3 tests/check_ledger.py` rejected the missing ledger. Regression tests then exposed gaps for changed priorities, placeholder owners, later-phase prerequisites, unauthorized future work and phase closure without skill evidence. Green: `python3 scripts/verify.py ledger` passed six tests and verified all 70 IDs; `python3 scripts/verify.py ledger G05` passed independently. |
| Compatibility and user-facing skill | Compatibility and skill owner | Identify tested versus proposed configurations; update user instructions and actual command inventory | `docs/compatibility.md` covers all 16 owner-stack entries. Stock `nvim --clean --headless -n -i NONE` on macOS with Neovim 0.12.4 passed a Habamax/split/Markdown/extmark smoke check. `.opencode/skills/knowledge-management/SKILL.md` updated to state that there is no CLI. |
| Candidate review and skill reconciliation | Independent Phase 0 reviewer | Review the integrated files, verify examples and inventory, report findings to the orchestrator for resolution | Passed the local review and skill gate. |

## Independent Phase 0 skill and candidate review

The independent reviewer checked the updated skill against the integrated
checkout. There is no product CLI, so there are no runtime help commands or
CLI examples to test. In a temporary workspace, the reviewer reused a label,
found a title candidate, created a new note, resolved its relative link and
confirmed that the target was unchanged. The reviewer also parsed the
documented backend and CLI JSON examples. Findings led to clarification of
refresh ordering, lossless CLI path identities and optional frontmatter. A
subsequent review confirmed these changes and passed the skill gate.

The final local review also confirmed that the missing-tool test injects
`FileNotFoundError` rather than relying on Windows executable search behavior:
`python3 -B scripts/verify.py infra` and `python3 -B scripts/verify.py ledger`
both passed independently.

## Integrated evidence and progression decision

- macOS arm64: `python3 scripts/verify.py` passed on both pinned lanes
  (Neovim 0.10.0 / Rust and Cargo 1.61.0; Neovim 0.12.4 / Rust and Cargo
  1.100.1). The staged candidate was exported via `git checkout-index` to
  a temporary path with spaces and an isolated home; both lanes and
  `python3 scripts/verify.py ledger G05` passed there, and the source files
  were byte-identical after verification. See [verification](verification.md)
  for selectors and coverage.
- The owner approved moving into Phase 1 once both local macOS lanes passed.
  Phase 0 closed on that evidence and the independent skill review.
- The [first hosted run](https://github.com/danielPrice01/Igneous/actions/runs/49136984974)
  passed four jobs; Windows failed before verification because the Neovim
  action required `unzip`. Commit `4f1de9c` uses PowerShell extraction and
  checks the Windows archive hash. All six jobs passed in the
  [replacement run](https://github.com/danielPrice01/Igneous/actions/runs/49137201727).
  These results apply to the Phase 0 probes.
- Installer review found that the first Neovim action pin lacked its compiled
  entry point. The workflow pins the packaged v1.6.1 release; review confirmed
  its entry point and the expected upstream archive for each OS/version pair.
- Owner plugin revisions/configuration, the identities of FloatingWindow and
  home, and attached terminal/tmux behavior remain unverified. These are
  inputs for the later [compatibility checks](compatibility.md).

## Change control and handoff

Before assigning implementation, the orchestrator checks the feature ledger and
records the exact prerequisite milestone for any partially delivered feature. The
accountable agent records baseline results, file paths, acceptance cases and the
command and **observed reason** for each red test before changing production code.
After implementation, record feature-specific green results and known gaps.
Independent review and full integration results are separate entries. A blocker
stays open until an observed result or owner decision resolves it. Update the
skill on public-interface changes and reconcile it at every phase gate.

Parallel writers use distinct worktrees. The orchestrator integrates shared
contracts and lockfiles, and compares results on the candidate. Phase progression,
release and remote operations are separate decisions: no push or release was
requested here.

Phase 1 begins with G01: specify and test lazy activation, configuration
validation, health and repeatable teardown before adding product code. A01/A02
then prove rendering and source-mode safety together, with stock-editor and
available G03 compatibility checks.
