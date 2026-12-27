# SK tools

Three drawing tools of this fork, in the last section (SK) of the Fibonacci and Gann flyout:
**SK Retracement**, **SK Extension** and **SK Extension+**. They are rebuilt from the tools
Retracement, Extension and Extension+ of SK Charts (`frontend/src/tools` there), so the rules below are that
program's. They are `Geometry::Fib` drawings with kinds of their own; storage, undo, sync, templates and
the Object tree are every drawing's.

| File | What it holds |
|---|---|
| `src/model/fib/sk.rs` | when a box starts and ends, the note a new drawing gets; pure, with tests |
| `src/model/fib/sk_past.rs` | which bars from before the first loaded one are needed, and cutting them to it; pure, with tests |
| `src/workspace/chart/sk_past.rs` | reading them, one request at a time, and handing them to the card |
| `src/ui/drawing/layer/sk_shapes.rs` | the projection, and painting what a `Screen` has no field for |
| `src/ui/drawing/layer/sk_tests.rs` | tests of the projection |

## Rules

- **Retracement**: R1, R2. Levels 38.2, 50, 55.9, 61.8, 66.7 and 78.6 % back from R2. The box lies between
  50 and 66.7 %, green after a rise and red after a fall. It starts at R2 and ends at the first bar
  that trades past R2.
- **Extension**: 0, A, B. Levels 100, 161.8, 180.9 and 200 % of the move 0 to A, from B. The box lies between
  161.8 and 200 %, red for a rise and green for a fall. It starts at the first bar after A that
  trades past A; until then there is none. Once a wick touched 161.8 %, the first later bar that takes back
  more than 38.2 % of the move from 0 to its extreme ends it. Point C is at 180.9 %, three bars
  from the box's left edge.
- **Extension+**: the extension over the retracement from 0 to A, which already shows while B is placed.
- A box that has not ended reaches ten bars past the newest one and is at least 30 bars wide.
- A **dashed** level is a helper. It shows while the pointer is over its box or the drawing is
  selected, and so does the line from R1 to R2. A level made solid on the Levels page always shows.
  38.2 % stays in sight until the price has come back to 50 %.
- The box's edges are fixed: the Levels page changes the lines, not the box.
- The note is the drawing's text. A new drawing gets the chart's timeframe and `BC` or `ZB`
  (`W - BC`); in the Extension+ the retracement's box repeats what stands before the ` - `.

## Before the first loaded bar

A box is decided by every bar since R2 (or A). When that point is older than the chart's first bar, as
a weekly drawing's is on an hourly chart, the time between is read apart from the chart's own candles.

- It is read in the timeframe **the note begins with** (`W - BC`), so changing that text changes what
  is read; a note without one counts as `D`. Finer bars are not used, as the point stands on a bar of
  that length. Where that would take more than 5,000 bars, the next longer preset that does not is used.
- All drawings of one timeframe share one request. Nothing is saved; a chart reads it again after
  a restart or a change of market. A failure that may pass is tried again after 15 seconds.
- The bar the loaded ones begin in counts with a high or low only when they do not reach it
  themselves.
- What a longer bar holds from the time after the point within its own length is not seen. This only
  matters for a drawing that is read in longer bars than its own.
- A source that serves no older pages (`service::pages_back`) or no candles that old shows the points
  and the extension's lines without a box, and so does a chart until the answer is there.

## Differences from SK Charts

- There a drawing remembers how its box went on, per timeframe, and reads what it lacks. Here nothing
  is remembered: what is needed is read each time (above).
- There helper lines never show because a drawing is selected.
- The colours of the two fills are not a setting; their opacity is.
