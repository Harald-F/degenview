//! What happened before the first bar a chart has loaded, as far as the SK tools' boxes need it:
//! bars of a longer timeframe, read apart from the chart's own. This is which are needed, and how
//! they are cut to end where the loaded ones begin. The request is `workspace::chart::sk_past`.
//! Pure: no egui types, no network.

use degenview_market_core::{Kline, Timeframe};
use std::collections::BTreeMap;

/// The most bars a drawing's past is read in; an older one is read in longer bars.
const MAX_BARS: i64 = 5_000;
/// The timeframe of a drawing whose note does not say one.
const UNSAID: Timeframe = Timeframe::DAY_1;
const DAY_MS: i64 = 24 * 60 * 60 * 1_000;
/// How long a market with closing hours can go without a bar: a long weekend.
const LONGEST_CLOSE_MS: i64 = 5 * DAY_MS;

/// Bars of one timeframe, every one from before the first loaded bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    pub timeframe: Timeframe,
    pub bars: Vec<Kline>,
}

/// The past of one chart, in as many timeframes as its drawings need.
#[derive(Debug, Default)]
pub struct Past {
    /// Differs between two pasts of one chart.
    revision: u64,
    /// The finest first.
    stretches: Vec<Stretch>,
}

/// Nothing known, for a test's projection.
#[cfg(test)]
pub static UNKNOWN: Past = Past {
    revision: 0,
    stretches: Vec::new(),
};

impl Past {
    pub fn new(revision: u64, mut stretches: Vec<Stretch>) -> Self {
        stretches.sort_by_key(|stretch| stretch.timeframe.nominal_ms());
        Self {
            revision,
            stretches,
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The bars that say what happened since `time_ms` to a drawing made on `drawn`, from the one
    /// that time is in; empty when that is not known. Never finer ones than the drawing's: its
    /// points stand on bars of that length, and what happened within one of them is not after it.
    pub fn since(&self, drawn: Option<Timeframe>, time_ms: i64) -> &[Kline] {
        let drawn = drawn.unwrap_or(UNSAID).nominal_ms();
        self.stretches
            .iter()
            .filter(|stretch| stretch.timeframe.nominal_ms() >= drawn)
            .find_map(|stretch| {
                let taken = stretch.bars.partition_point(|bar| bar.open_time <= time_ms);
                (taken > 0).then(|| &stretch.bars[taken - 1..])
            })
            .unwrap_or_default()
    }
}

/// `series` up to where the `loaded` bars begin. The bar they begin in counts with what only the
/// time before them can have brought: a high or low they do not reach themselves.
pub fn before(series: &[Kline], loaded: &[Kline]) -> Vec<Kline> {
    let Some(first) = loaded.first() else {
        return Vec::new();
    };
    let taken = series.partition_point(|bar| bar.open_time < first.open_time);
    let mut bars = series[..taken].to_vec();
    let end = series.get(taken).map_or(i64::MAX, |next| next.open_time);
    if end > first.open_time
        && let Some(split) = bars.last_mut()
    {
        let shared = &loaded[..loaded.partition_point(|bar| bar.open_time < end)];
        let high = shared.iter().map(|bar| bar.high).fold(f64::MIN, f64::max);
        let low = shared.iter().map(|bar| bar.low).fold(f64::MAX, f64::min);
        let (open, close) = (split.open, first.open);
        if split.high <= high {
            split.high = open.max(close);
        }
        if split.low >= low {
            split.low = open.min(close);
        }
        split.close = close;
    }
    bars
}

/// What a market can be asked for.
pub struct Offer<F> {
    /// Whether it has the past of a timeframe.
    pub serves: F,
    /// Whether it closes, so that a time can lie in no bar.
    pub closes: bool,
}

impl<F: Fn(Timeframe) -> bool> Offer<F> {
    /// How far before a point bars of `timeframe` are asked for, so that the one it is in is there.
    fn lead_ms(&self, timeframe: Timeframe) -> i64 {
        let close = if self.closes { LONGEST_CLOSE_MS } else { 0 };
        // A calendar month is longer than the nominal one.
        timeframe.nominal_ms() + close + if timeframe.is_intraday() { 0 } else { DAY_MS }
    }

    /// The timeframe the past of a drawing made on `drawn` is read in, `span_ms` of it: its own,
    /// or the shortest longer one that takes few enough bars.
    fn reading(&self, drawn: Timeframe, span_ms: i64) -> Option<Timeframe> {
        let own = drawn.nominal_ms();
        let mut longest = None;
        for timeframe in std::iter::once(drawn)
            .chain(
                Timeframe::PRESETS
                    .into_iter()
                    .filter(|preset| preset.nominal_ms() > own),
            )
            .filter(|timeframe| (self.serves)(*timeframe))
        {
            longest = Some(timeframe);
            if span_ms / timeframe.nominal_ms() <= MAX_BARS {
                break;
            }
        }
        longest
    }
}

/// What was read, or is to be read, of the past: bars of `timeframe` that open from `from` on, up
/// to the bar that was the first loaded one, at `until`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reach {
    pub timeframe: Timeframe,
    pub from: i64,
    pub until: i64,
}

impl Reach {
    /// The end of the span to ask for: the bar after the one `until` is in tells where that ends.
    pub fn end_ms(&self) -> i64 {
        self.until + 2 * self.timeframe.nominal_ms()
    }

    /// The most bars that can open in that span.
    pub fn most_bars(&self) -> usize {
        let bars = (self.end_ms() - self.from) / self.timeframe.shortest_ms() + 2;
        usize::try_from(bars).unwrap_or_default()
    }
}

/// What is missing for `points`, each the timeframe its drawing was made on and when the point is
/// that starts its box, on a chart whose first loaded bar is at `first`, while `held` was read.
pub fn missing<F: Fn(Timeframe) -> bool>(
    points: impl IntoIterator<Item = (Option<Timeframe>, i64)>,
    first: i64,
    held: &[Reach],
    offer: &Offer<F>,
) -> Vec<Reach> {
    let mut wanted: BTreeMap<i64, Reach> = BTreeMap::new();
    for (drawn, time_ms) in points {
        if time_ms >= first {
            continue;
        }
        let drawn = drawn.unwrap_or(UNSAID);
        // Measured from where a reach ended: a chart that has paged back since needs no other.
        let known = held.iter().any(|reach| {
            reach.from <= time_ms
                && reach.until >= first
                && offer.reading(drawn, reach.until - time_ms) == Some(reach.timeframe)
        });
        if known {
            continue;
        }
        let Some(timeframe) = offer.reading(drawn, first - time_ms) else {
            continue;
        };
        let from = time_ms - offer.lead_ms(timeframe);
        wanted
            .entry(timeframe.nominal_ms())
            .and_modify(|reach| reach.from = reach.from.min(from))
            .or_insert(Reach {
                timeframe,
                from,
                until: first,
            });
    }
    wanted.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 60 * 60 * 1_000;

    fn bar(open_time: i64, high: f64, low: f64) -> Kline {
        Kline {
            open_time,
            close_time: open_time,
            open: low,
            high,
            low,
            close: high,
            volume: 1.0,
        }
    }

    fn all_day() -> Offer<impl Fn(Timeframe) -> bool> {
        Offer {
            serves: |_| true,
            closes: false,
        }
    }

    #[test]
    fn the_bar_the_loaded_ones_begin_in_counts_with_what_they_did_not_see() {
        let days = [
            bar(0, 10.0, 5.0),
            bar(DAY_MS, 30.0, 4.0),
            bar(2 * DAY_MS, 99.0, 1.0),
        ];
        // Loaded from noon of the second day: they reach its low, not its high.
        let loaded = [
            bar(DAY_MS + 12 * HOUR, 20.0, 8.0),
            bar(DAY_MS + 13 * HOUR, 18.0, 4.0),
            bar(2 * DAY_MS, 99.0, 1.0),
        ];
        let past = before(&days, &loaded);
        assert_eq!(past.len(), 2);
        assert_eq!(past[0], days[0]);
        assert_eq!((past[1].high, past[1].low), (30.0, 4.0), "its open was 4");
        let above = [bar(0, 10.0, 5.0), bar(DAY_MS, 20.0, 6.0)];
        let past = before(&above, &loaded[..1]);
        assert_eq!(
            (past[1].high, past[1].low),
            (8.0, 6.0),
            "the high is theirs"
        );

        // Where they begin with a bar, that bar is theirs altogether.
        assert_eq!(before(&days, &loaded[2..]), days[..2]);
        assert!(before(&days, &[]).is_empty());
    }

    #[test]
    fn a_drawing_reads_bars_of_its_own_timeframe_or_the_next_longer_that_reach_it() {
        let stretch = |timeframe, from: i64| Stretch {
            timeframe,
            bars: vec![bar(from, 2.0, 1.0), bar(from + 7 * DAY_MS, 2.0, 1.0)],
        };
        let past = Past::new(
            1,
            vec![
                stretch(Timeframe::WEEK_1, 0),
                stretch(Timeframe::HOUR_4, 3 * DAY_MS),
            ],
        );
        let starts = |drawn, time| past.since(drawn, time).first().map(|bar| bar.open_time);
        let recent = 4 * DAY_MS;
        assert_eq!(starts(Some(Timeframe::HOUR_1), recent), Some(3 * DAY_MS));
        assert_eq!(starts(Some(Timeframe::HOUR_1), DAY_MS), Some(0));
        assert_eq!(starts(Some(Timeframe::WEEK_1), recent), Some(0));
        assert_eq!(starts(None, recent), Some(0), "as one of a daily chart");
        assert_eq!(starts(Some(Timeframe::HOUR_1), -1), None);
        assert_eq!(starts(Some(Timeframe::MONTH_1), recent), None);
    }

    #[test]
    fn only_what_is_not_loaded_and_not_held_is_asked_for() {
        let first = 1_000 * DAY_MS;
        let week = Some(Timeframe::WEEK_1);
        let ask = |points: &[(Option<Timeframe>, i64)], held: &[Reach]| {
            missing(points.iter().copied(), first, held, &all_day())
        };
        assert!(ask(&[(week, first), (week, first + DAY_MS)], &[]).is_empty());

        // One request for all the drawings of a timeframe, from the oldest one's point.
        let points = [
            (week, 900 * DAY_MS),
            (week, 700 * DAY_MS),
            (None, 990 * DAY_MS),
        ];
        let asked = ask(&points, &[]);
        assert_eq!(
            asked
                .iter()
                .map(|reach| (reach.timeframe, reach.from, reach.until))
                .collect::<Vec<_>>(),
            [
                (Timeframe::DAY_1, 988 * DAY_MS, first),
                (Timeframe::WEEK_1, 692 * DAY_MS, first)
            ]
        );
        assert!(ask(&points, &asked).is_empty(), "held by now");
        // An older drawing, or a chart that has fewer bars than it had, needs more.
        assert_eq!(ask(&[(week, 600 * DAY_MS)], &asked).len(), 1);
        let later = missing(points, first + DAY_MS, &asked, &all_day());
        assert_eq!(later.len(), 2);
    }

    #[test]
    fn an_old_drawing_of_a_short_timeframe_is_read_in_longer_bars() {
        let first = 4_000 * DAY_MS;
        let of = |days: i64, offer: &Offer<fn(Timeframe) -> bool>| {
            let point = (Some(Timeframe::MINUTE_15), first - days * DAY_MS);
            missing([point], first, &[], offer)
                .first()
                .map(|reach| reach.timeframe)
        };
        let every = Offer::<fn(Timeframe) -> bool> {
            serves: |_| true,
            closes: false,
        };
        assert_eq!(of(50, &every), Some(Timeframe::MINUTE_15));
        assert_eq!(of(100, &every), Some(Timeframe::MINUTE_30));
        assert_eq!(of(365, &every), Some(Timeframe::HOUR_2));
        let days = Offer::<fn(Timeframe) -> bool> {
            serves: |timeframe| !timeframe.is_intraday(),
            closes: true,
        };
        assert_eq!(of(50, &days), Some(Timeframe::DAY_1));
        let none = Offer::<fn(Timeframe) -> bool> {
            serves: |_| false,
            closes: true,
        };
        assert_eq!(of(50, &none), None);
    }

    #[test]
    fn a_chart_that_pages_back_asks_for_nothing_again() {
        let first = 4_000 * DAY_MS;
        let point = (Some(Timeframe::MINUTE_15), first - 100 * DAY_MS);
        let held = missing([point], first, &[], &all_day());
        // With 60 days loaded the drawing's own bars would do, but what is held does as well.
        assert!(missing([point], first - 60 * DAY_MS, &held, &all_day()).is_empty());
    }
}
