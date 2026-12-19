---
title: "Counting calls"
tags: [methods, soundscape, statistics]
parameters:
  window_seconds: 12
  channels: [near, far]
---

# Counting calls

Compare matched twelve-second windows from [[Bridge]]. Use `:IgneousTOC` to distinguish the two **Notes** headings. [Jump to the second one](#notes-1).

## Paired observations

| Window | Near | Far | Difference |
| :--- | ---: | ---: | ---: |
| Before | 4 | 4 | 0 |
| During | 1 | 3 | 2 |
| After | 4 | 5 | 1 |

The mean difference is $\bar{d} = 1$. Try the display options `render_math`, `render_tables` and `render_code` if enabled in your setup.

$$
\bar{d} = \frac{1}{n} \sum_{i=1}^{n} (F_i - N_i)
$$

```python
near = [4, 1, 4]
far = [4, 3, 5]
differences = [f - n for n, f in zip(near, far)]
# [[This is sample code, not a link]]
```

## Notes

One missed phrase can change a short count substantially.

### Processing order

Put the cursor inside the fence and run `:IgneousMermaid`.

```mermaid
flowchart LR
A[Record] --> B[Align]
B --> C[Count]
C --> D[Compare]
```

## Notes

This is the second heading. Do not count the literal example `[example](absent.md)` as a link. Return to [the notebook](../Start%20Here.md).
