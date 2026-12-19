# Igneous manual tests

Start in **notes** for a working notebook. The papers, authors, identifiers and observations are fictional test data. Each of the three folders is an independent vault. Open one at a time so the deliberate errors stay separate. If you set `IGNEOUS_CONFIG`, use a shell without its workspace override for this session.

From the repository root, with the plugin installed, run

```sh
cd manual-testing/notes
nvim "Start Here.md"
```

Run `:checkhealth igneous` if a command is missing. The workspace features need the matching CLI and backend. Open Neovim from the vault directory so the pickers use the same root as the CLI.

## A five-minute tour

1. Open **Start Here.md**. Follow its checklist. Expect ten notes, three tagged `paper`, and one orphan, `Loose Ends.md`.
2. In the terminal, from `notes`, run `igneous validate`, `igneous check-links` and `igneous graph --orphans`. The first two should exit successfully.
3. Run `igneous duplicates`. Two captures share the identifier `sample-rain-03` after normalization. Neither should be changed.
4. Run `igneous tui`. Press Tab for the graph, `m` for the matrix, Escape to return and `q` to quit.
5. Try an external edit by opening `Field logs/Bridge.md` in another editor. Save a new heading, then use `:IgneousRefresh` and `:IgneousPick documents` in the first session. Keep edits in disposable copies if you want to repeat the tour unchanged.

## Deliberately broken notes

From `diagnostics`, run `igneous check-links`. Expect exit 4 and four issues in `Problems.md`. Run `igneous validate` separately. Only `Bad tags.md` and `Bad YAML.md` should fail. Try fixing each in a copy and rerun both checks. The two copies of `Summary.md` are intentional.

## Rename exercise

Use a fresh copy of `rename-sandbox`. From that directory run `igneous rename-plan old.md new.md`. Expect two affected references in `index.md`. This command only previews changes.

For a real edit in the copy, close editors and run `igneous rename old.md new.md` on a supported macOS or Linux filesystem. Press Enter to test cancellation. Run it again and confirm only after reviewing the changes. Check `igneous check-links` and inspect the retained originals in the recovery directory. Windows supports the preview only.
