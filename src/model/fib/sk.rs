//! The SK tools: a retracement, an extension and an extension with its retracement, each with a
//! box whose ends the market's candles decide. This is the arithmetic of those boxes; the drawing
//! is `ui::drawing::layer::sk_shapes`. Rebuilt from SK Charts, whose rules the comments state.
//! Pure: no egui types.

use crate::model::drawings::tool::Tool;
use crate::model::fib::{FibKind, extension_price, retracement_price};
use crate::model::{Anchor, Geometry};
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

/// The candles a box is judged by.
#[derive(Clone, Copy, Debug)]
pub struct Candles<'a> {
    /// What is known from before the first loaded bar, in longer bars (see [`super::sk_past`]).
    pub past: &'a [Kline],
    /// The chart's own.
    pub loaded: &'a [Kline],
}

impl<'a> Candles<'a> {
    /// The bars after the one `time_ms` is in, or `None` when that bar is neither loaded nor in
    /// the past: what happened since is not known then.
    fn after(self, time_ms: i64) -> Option<impl Iterator<Item = &'a Kline>> {
        let from = |bars: &'a [Kline]| {
            let taken = bars.partition_point(|bar| bar.open_time <= time_ms);
            (taken > 0).then(|| &bars[taken..])
        };
        let (past, loaded) = match from(self.loaded) {
            Some(loaded) => (&[][..], loaded),
            None if self.loaded.is_empty() => return None,
            None => (from(self.past)?, self.loaded),
        };
        Some(past.iter().chain(loaded))
    }
}

/// The box of the retracement from `r1` to `r2`: it runs until a bar after `r2` trades past it.
/// `None` when what came after `r2` is not known, or the two are at one price.
pub fn retracement_box(candles: Candles, r1: Anchor, r2: Anchor) -> Option<RetracementBox> {
    let after = candles.after(r2.time_ms)?;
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
/// known. `None` before the breakout, when what came after `a` is not known, or without a move.
pub fn extension_box(candles: Candles, zero: Anchor, a: Anchor, b: Anchor) -> Option<ExtensionBox> {
    let after = candles.after(a.time_ms)?;
    if zero.price == a.price {
        return None;
    }
    let up = a.price > zero.price;
    let edge = extension_price(zero.price, a.price, b.price, EXTENSION_BOX[0], false)?;
    let mut since = after
        .skip_while(|bar| {
            if up {
                bar.high <= a.price
            } else {
                bar.low >= a.price
            }
        })
        .peekable();
    let start = since.peek()?.open_time;
    let mut extreme: Option<f64> = None;
    let mut end = None;
    for bar in since {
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
    Some(ExtensionBox { start, end })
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

/// The timeframe a drawing's note says it was made on; `None` when it says none.
pub fn drawn_on(note: &str) -> Option<Timeframe> {
    let named = note.split_once(NOTE_BREAK).map_or(note, |(first, _)| first);
    let named = named.trim().to_ascii_uppercase();
    let count = |digits: &str| digits.parse::<u16>().ok();
    let long = |digits: &str| {
        if digits.is_empty() {
            Some(1)
        } else {
            count(digits)
        }
    };
    let short = |letter| named.strip_prefix(letter).and_then(count);
    let (count, unit) = if let Some(count) = short('H') {
        (count, TimeUnit::Hour)
    } else if let Some(count) = short('M') {
        (count, TimeUnit::Minute)
    } else if let Some(count) = short('S') {
        (count, TimeUnit::Second)
    } else if let Some(digits) = named.strip_suffix('D') {
        (long(digits)?, TimeUnit::Day)
    } else if let Some(digits) = named.strip_suffix('W') {
        (long(digits)?, TimeUnit::Week)
    } else {
        (long(named.strip_suffix('M')?)?, TimeUnit::Month)
    };
    Timeframe::new(count, unit).ok()
}

/// The point the box of an SK drawing is counted from: what the bars did since decides the box.
pub fn box_start(geometry: &Geometry) -> Option<Anchor> {
    match geometry {
        Geometry::Fib {
            kind: FibKind::SkRetracement | FibKind::SkExtension | FibKind::SkExtensionPlus,
            points,
        } => points.get(1).copied(),
        _ => None,
    }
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

    fn loaded(bars: &[Kline]) -> Candles<'_> {
        Candles {
            past: &[],
            loaded: bars,
        }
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
            assert_eq!(retracement_box(loaded(&data), r1, r2), expected);
            assert_eq!(
                retracement_box(loaded(&mirrored(&data)), flipped(r1), flipped(r2)),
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
            retracement_box(loaded(&data), at(-9, 100.0), at(-5, 200.0)),
            None,
            "the second point is before the first bar"
        );
        // Only the second point has to be loaded.
        assert!(retracement_box(loaded(&data), at(-9, 100.0), at(0, 200.0)).is_some());
        assert_eq!(
            extension_box(loaded(&data), at(-9, 90.0), at(-5, 100.0), at(0, 95.0)),
            None
        );
        assert_eq!(retracement_box(loaded(&[]), at(0, 1.0), at(1, 2.0)), None);
        // Two points at one price have no direction.
        assert_eq!(
            retracement_box(loaded(&data), at(0, 100.0), at(1, 100.0)),
            None
        );
        assert_eq!(
            extension_box(loaded(&data), at(0, 100.0), at(1, 100.0), at(1, 90.0)),
            None
        );
    }

    #[test]
    fn an_extension_box_runs_from_the_breakout_to_the_correction() {
        // 100 to 150, back to 120: the near edge is 120 + 50 * 1.618 = 200.9.
        let (zero, a, b) = (at(0, 100.0), at(1, 150.0), at(2, 120.0));
        let check = |ranges: &[(f64, f64)], expected: Option<ExtensionBox>| {
            let data = bars(ranges);
            assert_eq!(extension_box(loaded(&data), zero, a, b), expected);
            assert_eq!(
                extension_box(
                    loaded(&mirrored(&data)),
                    flipped(zero),
                    flipped(a),
                    flipped(b)
                ),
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
    fn the_past_and_the_loaded_bars_decide_a_box_as_one_series() {
        // Wherever the loaded bars begin, the boxes are those of the whole series.
        let (zero, a, b) = (at(0, 100.0), at(1, 150.0), at(2, 120.0));
        let data = bars(&[
            (110.0, 100.0),
            (150.0, 140.0),
            (130.0, 120.0),
            (160.0, 130.0),
            (210.0, 180.0),
            (300.0, 200.0),
            (290.0, 223.0),
        ]);
        let whole = extension_box(loaded(&data), zero, a, b);
        let ended = ExtensionBox {
            start: 3,
            end: Some(6),
        };
        assert_eq!(whole, Some(ended));
        let retraced = retracement_box(loaded(&data), zero, a);
        assert_eq!(
            retraced.map(|found| (found.end, found.reached)),
            Some((Some(3), true))
        );
        for split in 2..data.len() {
            let candles = Candles {
                past: &data[..split],
                loaded: &data[split..],
            };
            assert_eq!(extension_box(candles, zero, a, b), whole, "from {split}");
            assert_eq!(retracement_box(candles, zero, a), retraced, "from {split}");
        }
        // A past that begins after the point leaves out what came before it.
        let short = Candles {
            past: &data[2..4],
            loaded: &data[4..],
        };
        assert_eq!(extension_box(short, zero, a, b), None);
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
        for timeframe in Timeframe::PRESETS {
            let note = note(Tool::SkExtension, timeframe);
            assert_eq!(drawn_on(&note), Some(timeframe), "{note}");
        }
        assert_eq!(drawn_on("h4"), Some(Timeframe::HOUR_4));
        for unsaid in ["", "BC", "wave - BC", "H0 - BC", "Ü - BC"] {
            assert_eq!(drawn_on(unsaid), None, "{unsaid}");
        }
        assert_eq!(note_timeframe("W - ZB"), "W");
        assert_eq!(note_timeframe("only words"), "");
    }
}
