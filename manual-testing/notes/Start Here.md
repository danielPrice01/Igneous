---
title: "Start here — the dawn chorus"
tags: [index, soundscape]
status: active
---

# Where did the dawn chorus go?

At **05:40** the first tram crossed the river. For twelve seconds the birds seemed to stop singing. Did they stop, or did the microphone stop picking them up?

> Listen to the gap before deciding what went silent.

## Follow the evidence

1. Put the cursor on [the bridge log](Field%20logs/Bridge.md#first-tram) and run `:IgneousFollowLink`. Expect the **First tram** heading.
2. Compare [[Field logs/Café terrace|the café terrace]] with the [rainy morning](Field%20logs/Rain.md).
3. Read the [masking paper](Papers/Masking.md), then use `:IgneousPick backlinks` and `:IgneousPick related`. Compare explicit links with shared labels.
4. Open the [analysis notebook](Methods/Counting.md) for a table, code, math, a diagram and repeated headings.

## Try the editor

- [ ] Run `:IgneousToggleCheckbox` on this line, then undo with `u`.
- [x] Switch between Normal, Insert and Visual modes. The source should stay intact.
- [ ] Run `:IgneousTOC` and jump back to **Follow the evidence**.
- [ ] Try `:IgneousPick! grep riverglass`. Expect this instruction and two field logs.
- [ ] Run `:IgneousLibrary add` and then `:IgneousLibrary bookmarks`.
- [ ] Save a collection with `:IgneousLibrary save reading --tag-all paper` and reopen it with `:IgneousLibrary open reading`.

---

## Explore the graph

Run `:IgneousRefresh` and `:IgneousGraph`. Try `:IgneousGraph ascii {"all":["paper"]}` for the three-paper subgraph. Use `:IgneousGraphOpen` on a note row. Close the split to return.

**Working hypothesis** — the change is *partly* an observation effect. The earlier claim that ~~every bird stopped~~ goes beyond the evidence.
