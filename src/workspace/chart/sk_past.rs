//! Reads what happened before a chart's first loaded bar for the SK drawings that begin there: a
//! box starts at a point of the drawing, and which bars ended it since has to be known. What is
//! needed and how it is cut is `model::fib::sk_past`; the drawings read it from the card.
//!
//! Nothing of it is saved. The chart keeps its own candles: these are read apart, one request at
//! a time.

use super::Chart;
use crate::model::Drawing;
use crate::model::fib::sk;
use crate::model::fib::sk_past::{Offer, Past, Reach, Stretch, before, missing};
use crate::service::{self, work_queue};
use degenview_market::error::{ErrorKind, ProviderError};
use degenview_market::venue::candles::CandleRequest;
use degenview_market_core::market::history::RETRY_AFTER;
use degenview_market_core::{Kline, Timeframe, VenueSymbol};
use eframe::egui;
use std::sync::Arc;
use std::time::Instant;

/// How long a market that never closes is open in a week.
const WHOLE_WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1_000;

type Answer = Result<Vec<Kline>, ProviderError>;

/// What a chart has read of its past, and the request out for more.
#[derive(Default)]
pub(super) struct SkPast {
    /// The market it is of, and the version of the user's own data it was read at.
    of: Option<(VenueSymbol, u64)>,
    /// One for each timeframe. No bars where the market has none that old.
    held: Vec<(Reach, Vec<Kline>)>,
    asked: Option<(Reach, work_queue::Pending<Answer>)>,
    retry_at: Option<Instant>,
    /// Grows with everything read, and the card's was made at this one and this first bar.
    revision: u64,
    handed: Option<(u64, i64)>,
}

impl SkPast {
    /// Takes the answer to `reach`. What failed for a reason that passes is asked for again later;
    /// any other says that there is nothing.
    fn take(&mut self, reach: Reach, answer: Answer, now: Instant) {
        let bars = match answer {
            Err(error) if error.is_transient() || error.kind == ErrorKind::Interrupted => {
                self.retry_at = Some(now + RETRY_AFTER);
                return;
            }
            answer => answer.unwrap_or_default(),
        };
        self.held
            .retain(|(held, _)| held.timeframe != reach.timeframe);
        self.held.push((reach, bars));
        self.revision += 1;
    }

    /// The past up to the first of `loaded`, if it is not the one handed out last.
    fn renewed(&mut self, loaded: &[Kline]) -> Option<Past> {
        let state = (self.revision, loaded.first()?.open_time);
        if self.handed == Some(state) || (self.held.is_empty() && self.handed.is_none()) {
            return None;
        }
        // Told apart by the first bar as well, which moves without anything being read.
        self.revision += 1;
        self.handed = Some((self.revision, state.1));
        Some(Past::new(
            self.revision,
            self.held
                .iter()
                .map(|(reach, bars)| Stretch {
                    timeframe: reach.timeframe,
                    bars: before(bars, loaded),
                })
                .collect(),
        ))
    }
}

impl Chart {
    /// Keeps the past the chart's SK drawings need: takes a finished request, starts the next one
    /// and hands what is known to the card.
    pub(super) fn update_sk_past(&mut self, ctx: &egui::Context) {
        let Some(first) = self.candles.first().map(|bar| bar.open_time) else {
            return;
        };
        let of = (self.venue_symbol(), self.candles_restated);
        if self.sk_past.of.as_ref() != Some(&of) {
            // The revision goes on, so that the card can tell this market's from the last one's.
            self.sk_past = SkPast {
                of: Some(of),
                revision: self.sk_past.revision + 1,
                handed: self.sk_past.handed,
                ..SkPast::default()
            };
        }
        let now = Instant::now();
        let source = self.source;
        if let Some((reach, request)) = &mut self.sk_past.asked
            && let Some(answer) = request.poll_or(|| Err(ProviderError::interrupted(source)))
        {
            let reach = *reach;
            self.sk_past.asked = None;
            self.sk_past.take(reach, answer, now);
        }
        // Unit tests must not touch the network.
        if !cfg!(test)
            && self.sk_past.asked.is_none()
            && self.sk_past.retry_at.is_none_or(|at| now >= at)
            && let Some(reach) = self.missing_sk_past(first)
        {
            self.request_sk_past(reach, ctx);
        }
        if let Some(past) = self.sk_past.renewed(&self.candles) {
            self.chart.set_sk_past(Arc::new(past));
        }
    }

    /// The first thing the drawings on the chart need and nothing holds.
    fn missing_sk_past(&self, first: i64) -> Option<Reach> {
        if !self.is_market() || !self.pm_series.is_empty() || self.borrowed_candles || self.partial
        {
            return None;
        }
        let points: Vec<(Option<Timeframe>, i64)> = self
            .drawings
            .iter()
            .filter(|drawing| !drawing.hidden())
            .filter_map(|drawing: &Drawing| {
                let start = sk::box_start(drawing.geometry()?)?;
                Some((sk::drawn_on(drawing.text()), start.time_ms))
            })
            .filter(|(_, time_ms)| *time_ms < first)
            .collect();
        if points.is_empty() {
            return None;
        }
        let listing = self.venue_symbol().listing();
        let offer = Offer {
            serves: |timeframe| {
                listing.serves(timeframe) && service::pages_back(self.source, timeframe)
            },
            closes: self.source.open_week(&self.symbol, self.grid()).ms < WHOLE_WEEK_MS,
        };
        let held: Vec<Reach> = self.sk_past.held.iter().map(|(reach, _)| *reach).collect();
        missing(points, first, &held, &offer).into_iter().next()
    }

    fn request_sk_past(&mut self, reach: Reach, ctx: &egui::Context) {
        let symbol = self.venue_symbol();
        let request =
            work_queue::start_for_older(self.source, &self.symbol, Some(ctx.into()), move || {
                service::fetch_candles(&CandleRequest::between(
                    &symbol,
                    reach.timeframe,
                    reach.from,
                    reach.end_ms(),
                    reach.most_bars(),
                ))
            });
        self.sk_past.asked = Some((reach, request));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Anchor, Drawing, DrawingCommand, Tool};
    use crate::workspace::test_support::candle;
    use degenview_market_core::DataSource;

    const DAY: i64 = 24 * 60 * 60 * 1_000;

    fn daily(days: std::ops::Range<i64>) -> Vec<Kline> {
        days.map(|day| candle(day * DAY, 100.0)).collect()
    }

    /// A daily chart from day 1,000 on, with a weekly retracement whose second point is at day 700.
    fn chart() -> Chart {
        let mut chart = Chart::blank(1, "BTCUSDT", DataSource::Binance);
        chart.candles = daily(1_000..1_010);
        let anchors = [(600, 50.0), (700, 150.0)].map(|(day, price)| Anchor {
            time_ms: day * DAY,
            price,
        });
        let tool = Tool::SkRetracement;
        let mut drawing = Drawing::build(tool, 7, &anchors, tool.default_style()).unwrap();
        drawing.set_text("W - BC");
        let market = chart.venue_symbol().as_str().to_owned();
        chart
            .drawings
            .apply(&market, vec![DrawingCommand::Add(drawing)]);
        chart
    }

    fn known(chart: &Chart) -> Vec<i64> {
        chart
            .chart
            .sk_past()
            .since(Some(Timeframe::WEEK_1), 700 * DAY)
            .iter()
            .map(|bar| bar.open_time / DAY)
            .collect()
    }

    #[test]
    fn a_drawing_from_before_the_loaded_bars_gets_its_past_once() {
        let ctx = egui::Context::default();
        let mut chart = chart();
        chart.update_sk_past(&ctx);
        assert!(known(&chart).is_empty());
        let reach = chart.missing_sk_past(1_000 * DAY).expect("a request");
        assert_eq!(reach.timeframe, Timeframe::WEEK_1);
        assert!(reach.from <= 693 * DAY);

        let weeks: Vec<Kline> = (99..=144)
            .map(|week| candle(week * 7 * DAY, 100.0))
            .collect();
        chart.sk_past.take(reach, Ok(weeks), Instant::now());
        assert_eq!(chart.missing_sk_past(1_000 * DAY), None);
        chart.update_sk_past(&ctx);
        let past = known(&chart);
        assert_eq!((past[0], past[past.len() - 1]), (700, 994));

        // Older bars are loaded: the past ends before them.
        chart.candles = daily(900..1_010);
        chart.update_sk_past(&ctx);
        assert_eq!(known(&chart).last(), Some(&896));
        assert_eq!(chart.missing_sk_past(900 * DAY), None);

        // Another market has a past of its own.
        chart.symbol = "ETHUSDT".to_owned();
        chart.update_sk_past(&ctx);
        assert!(known(&chart).is_empty());
        assert!(chart.missing_sk_past(900 * DAY).is_some());
    }

    #[test]
    fn a_failure_that_passes_is_asked_again_and_a_market_without_a_past_is_not() {
        let mut chart = chart();
        chart.update_sk_past(&egui::Context::default());
        let reach = chart.missing_sk_past(1_000 * DAY).unwrap();
        let failed = |kind| Err(ProviderError::new(DataSource::Binance, kind));
        let now = Instant::now();
        chart
            .sk_past
            .take(reach, failed(ErrorKind::RateLimited), now);
        assert_eq!(chart.sk_past.retry_at, Some(now + RETRY_AFTER));
        assert_eq!(chart.missing_sk_past(1_000 * DAY), Some(reach));
        chart
            .sk_past
            .take(reach, failed(ErrorKind::NoOlderData), now);
        assert_eq!(chart.missing_sk_past(1_000 * DAY), None);
    }
}
