//! The SK tools: a retracement, an extension and an extension with its retracement, each with a
//! box whose ends the market's candles decide. This is the arithmetic of those boxes; the drawing
//! is `ui::drawing::layer::sk_shapes`. Rebuilt from SK Charts, whose rules the comments state.
//! Pure: no egui types.

use crate::model::Anchor;
use crate::model::drawings::tool::Tool;
use crate::model::fib::{extension_price, retracement_price};
use degenview_market_core::{Kline, TimeUnit, Timeframe};

/// The levels a retracement's box lies between.
pub const RETRACEMENT_BOX: [f64; 2] = [0.5, 0.667];
/// The levels an extension's box lies between, the near one first.
pub const EXTENSION_BOX: [f64; 2] = [1.618, 2.0];
/// The level an extension's point C sits on.
pub const POINT_C: f64 = 1.809;
/// The helper level that stays in sight until the price has come back to the box.
pub const SHALLOW: f64 = 0.382;
/// How many bars right of the box's left edge point C sits.
pub const POINT_C_BARS: f64 = 3.0;
/// A box that has not ended reaches this many bars past the newest one,
const FUTURE_BARS: f64 = 10.0;
/// and is at least this many bars wide.
const MIN_WIDTH_BARS: f64 = 30.0;
/// The share of the move from point 0 to its extreme a correction takes back to end an
/// extension's box.
const CORRECTION: f64 = 0.382;

/// What the candles say about a retracement's box, which starts at its second point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RetracementBox {
    /// When the price broke out past the second point, which ends the box; `None` while it runs.
    pub end: Option<i64>,
    /// The price came back as far as the box's near edge.
    pub reached: bool,
}

/// What the candles say about an extension's box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtensionBox {
    /// When the price broke out past point A, which starts the box.
    pub start: i64,
    /// When the move was corrected, which ends it; `None` while it runs.
    pub end: Option<i64>,
}

/// The bars after the one `time_ms` is in, or `None` when that bar is not loaded: what happened
/// between it and the first loaded one is not known then.
fn bars_after(bars: &[Kline], time_ms: i64) -> Option<&[Kline]> {
    let taken = bars.partition_point(|bar| bar.open_time <= time_ms);
    (taken > 0).then(|| &bars[taken..])
}

/// The box of the retracement from `r1` to `r2`: it runs until a bar after `r2` trades past it.
/// `None` when `r2` is before the loaded bars, or the two are at one price.
pub fn retracement_box(bars: &[Kline], r1: Anchor, r2: Anchor) -> Option<RetracementBox> {
    let after = bars_after(bars, r2.time_ms)?;
    if r1.price == r2.price {
        return None;
    }
    let up = r2.price > r1.price;
    let near = retracement_price(r1.price, r2.price, RETRACEMENT_BOX[0], false)?;
    let mut reached = false;
    for bar in after {
        reached |= if up {
            bar.low <= near
        } else {
            bar.high >= near
        };
        let past = if up {
            bar.high > r2.price
        } else {
            bar.low < r2.price
        };
        if past {
            return Some(RetracementBox {
                end: Some(bar.open_time),
                reached,
            });
        }
    }
    Some(RetracementBox { end: None, reached })
}

/// The box of the extension of the move `zero` to `a` from `b`. It starts with the first bar after
/// `a` that trades past it. Once a wick has touched the box's near edge, the first later bar that
/// takes back more than 38.2 % of the move from `zero` to the extreme since ends it: a bar's own
/// extreme counts only for the bars after it, as which of its high and low came first is not
/// known. `None` before the breakout, when `a` is before the loaded bars, or without a move.
pub fn extension_box(bars: &[Kline], zero: Anchor, a: Anchor, b: Anchor) -> Option<ExtensionBox> {
    let after = bars_after(bars, a.time_ms)?;
    if zero.price == a.price {
        return None;
    }
    let up = a.price > zero.price;
    let edge = extension_price(zero.price, a.price, b.price, EXTENSION_BOX[0], false)?;
    let breakout = after.iter().position(|bar| {
        if up {
            bar.high > a.price
        } else {
            bar.low < a.price
        }
    })?;
    let mut extreme: Option<f64> = None;
    let mut end = None;
    for bar in &after[breakout..] {
        let farthest = if up { bar.high } else { bar.low };
        match extreme {
            Some(so_far) => {
                let limit = so_far - (so_far - zero.price) * CORRECTION;
                if if up {
                    bar.low < limit
                } else {
                    bar.high > limit
                } {
                    end = Some(bar.open_time);
                    break;
                }
                extreme = Some(if up {
                    so_far.max(farthest)
                } else {
                    so_far.min(farthest)
                });
            }
            None => {
                let touched = if up {
                    farthest >= edge
                } else {
                    farthest <= edge
                };
                extreme = touched.then_some(farthest);
            }
        }
    }
    Some(ExtensionBox {
        start: after[breakout].open_time,
        end,
    })
}

/// Where (in bars) a box that has not ended stops: a little past the newest bar, and never so
/// near its start that it is only a few bars wide.
pub fn open_end(newest: f64, start: f64) -> f64 {
    (newest + FUTURE_BARS).max(start + MIN_WIDTH_BARS)
}

/// What a new drawing says in its box: the timeframe it was drawn on and the tool's own note,
/// `W - BC`. `None` for a tool that is not one of these.
pub fn first_note(tool: Tool, timeframe: Timeframe) -> Option<String> {
    let note = match tool {
        Tool::SkRetracement => "BC",
        Tool::SkExtension | Tool::SkExtensionPlus => "ZB",
        _ => return None,
    };
    Some(format!("{}{NOTE_BREAK}{note}", short_timeframe(timeframe)))
}

/// What stands between the timeframe and the note.
const NOTE_BREAK: &str = " - ";

/// The timeframe a note starts with, which an extension's own retracement repeats in its box;
/// empty when the note does not have one.
pub fn note_timeframe(note: &str) -> &str {
    note.split_once(NOTE_BREAK).map_or("", |(first, _)| first)
}

/// A timeframe as traders write it: `M`, `W`, `D`, `H4`, `M15`.
fn short_timeframe(timeframe: Timeframe) -> String {
    let count = timeframe.count();
    let long = |letter: &str| {
        if count == 1 {
            letter.to_owned()
        } else {
            format!("{count}{letter}")
        }
    };
    match timeframe.unit() {
        TimeUnit::Month => long("M"),
        TimeUnit::Week => long("W"),
        TimeUnit::Day => long("D"),
        TimeUnit::Hour => format!("H{count}"),
        TimeUnit::Minute => format!("M{count}"),
        TimeUnit::Second => format!("S{count}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bars a unit of time apart from 0, each a high and a low.
    fn bars(ranges: &[(f64, f64)]) -> Vec<Kline> {
        ranges
            .iter()
            .enumerate()
            .map(|(index, (high, low))| Kline {
                open_time: index as i64,
                close_time: index as i64,
                open: *low,
                high: *high,
                low: *low,
                close: *high,
                volume: 1.0,
            })
            .collect()
    }

    fn at(time_ms: i64, price: f64) -> Anchor {
        Anchor { time_ms, price }
    }

    /// The same bars and points upside down, so that every rule is checked both ways.
    fn mirrored(data: &[Kline]) -> Vec<Kline> {
        data.iter()
            .map(|bar| Kline {
                high: 300.0 - bar.low,
                low: 300.0 - bar.high,
                ..*bar
            })
            .collect()
    }

    fn flipped(anchor: Anchor) -> Anchor {
        at(anchor.time_ms, 300.0 - anchor.price)
    }

    #[test]
    fn a_retracement_box_ends_where_the_price_breaks_out_past_its_second_point() {
        let (r1, r2) = (at(0, 100.0), at(1, 200.0));
        let check = |ranges: &[(f64, f64)], expected: Option<RetracementBox>| {
            let data = bars(ranges);
            assert_eq!(retracement_box(&data, r1, r2), expected);
            assert_eq!(
                retracement_box(&mirrored(&data), flipped(r1), flipped(r2)),
                expected,
                "falling"
            );
        };
        // Equal to the second point is no breakout, and nor is the point's own bar.
        check(
            &[(110.0, 100.0), (201.0, 150.0), (200.0, 170.0)],
            Some(RetracementBox {
                end: None,
                reached: false,
            }),
        );
        check(
            &[
                (110.0, 100.0),
                (200.0, 150.0),
                (190.0, 150.0),
                (201.0, 180.0),
                (250.0, 90.0),
            ],
            Some(RetracementBox {
                end: Some(3),
                reached: true,
            }),
        );
        // Coming back after the breakout is not the box's.
        check(
            &[
                (110.0, 100.0),
                (200.0, 150.0),
                (201.0, 180.0),
                (150.0, 90.0),
            ],
            Some(RetracementBox {
                end: Some(2),
                reached: false,
            }),
        );
    }

    #[test]
    fn a_box_whose_point_is_not_loaded_is_not_known() {
        let data = bars(&[(110.0, 100.0), (120.0, 110.0)]);
        assert_eq!(
            retracement_box(&data, at(-9, 100.0), at(-5, 200.0)),
            None,
            "the second point is before the first bar"
        );
        // Only the second point has to be loaded.
        assert!(retracement_box(&data, at(-9, 100.0), at(0, 200.0)).is_some());
        assert_eq!(
            extension_box(&data, at(-9, 90.0), at(-5, 100.0), at(0, 95.0)),
            None
        );
        assert_eq!(retracement_box(&[], at(0, 1.0), at(1, 2.0)), None);
        // Two points at one price have no direction.
        assert_eq!(retracement_box(&data, at(0, 100.0), at(1, 100.0)), None);
        assert_eq!(
            extension_box(&data, at(0, 100.0), at(1, 100.0), at(1, 90.0)),
            None
        );
    }

    #[test]
    fn an_extension_box_runs_from_the_breakout_to_the_correction() {
        // 100 to 150, back to 120: the near edge is 120 + 50 * 1.618 = 200.9.
        let (zero, a, b) = (at(0, 100.0), at(1, 150.0), at(2, 120.0));
        let check = |ranges: &[(f64, f64)], expected: Option<ExtensionBox>| {
            let data = bars(ranges);
            assert_eq!(extension_box(&data, zero, a, b), expected);
            assert_eq!(
                extension_box(&mirrored(&data), flipped(zero), flipped(a), flipped(b)),
                expected,
                "falling"
            );
        };
        let start = [(110.0, 100.0), (150.0, 140.0), (130.0, 120.0)];
        let with = |more: &[(f64, f64)]| [&start[..], more].concat();
        check(&with(&[(150.0, 125.0)]), None);
        // A deep fall before the box was touched does not end it.
        check(
            &with(&[(151.0, 130.0), (200.0, 101.0)]),
            Some(ExtensionBox {
                start: 3,
                end: None,
            }),
        );
        // Touched at 210: 38.2 % of 100 to 210 taken back is 167.98. The touching bar's own low
        // does not count, and the extreme moves on to 300, where it is 223.6.
        check(
            &with(&[(160.0, 130.0), (210.0, 101.0), (205.0, 168.0)]),
            Some(ExtensionBox {
                start: 3,
                end: None,
            }),
        );
        check(
            &with(&[
                (160.0, 130.0),
                (210.0, 101.0),
                (300.0, 168.0),
                (290.0, 223.0),
                (290.0, 100.0),
            ]),
            Some(ExtensionBox {
                start: 3,
                end: Some(6),
            }),
        );
    }

    #[test]
    fn an_open_box_reaches_past_the_newest_bar_and_is_never_narrow() {
        assert_eq!(open_end(100.0, 20.0), 110.0);
        assert_eq!(open_end(100.0, 95.0), 125.0);
    }

    #[test]
    fn a_new_drawing_names_its_timeframe_and_its_box() {
        let note = |tool, timeframe| first_note(tool, timeframe).unwrap();
        assert_eq!(note(Tool::SkRetracement, Timeframe::WEEK_1), "W - BC");
        assert_eq!(note(Tool::SkExtension, Timeframe::HOUR_4), "H4 - ZB");
        assert_eq!(
            note(Tool::SkExtensionPlus, Timeframe::MINUTE_15),
            "M15 - ZB"
        );
        assert_eq!(note(Tool::SkRetracement, Timeframe::MONTH_1), "M - BC");
        assert_eq!(note(Tool::SkRetracement, Timeframe::DAY_3), "3D - BC");
        assert_eq!(first_note(Tool::FibRetracement, Timeframe::DAY_1), None);
        assert_eq!(note_timeframe("W - ZB"), "W");
        assert_eq!(note_timeframe("only words"), "");
    }
}
