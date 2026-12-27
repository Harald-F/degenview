//! The SK tools projected onto the plot: a box between two levels, the levels that only help to
//! judge it, and the named points. Where a box starts and ends is `model::fib::sk`.
//!
//! A level drawn dashed is a helper: it shows while the pointer is over its box or the drawing is
//! selected. One the user makes solid always shows. What a [`Screen`] has no place for (the
//! helpers, the points' names, the note in the corner of a box) is in [`Extras`].

use super::Projection;
use super::draw::{Emphasis, stroke_path, text_galley};
use super::fib_shapes::{OFF_PLOT, band_between, fib_style, label_text, look, styled};
use super::shape::{Screen, Styled, vertex_handles};
use crate::model::Anchor;
use crate::model::chart::kind::{LineDash, Rgba};
use crate::model::drawings::style::DrawingStyle;
use crate::model::fib::style::{FibLevel, FibStyle};
use crate::model::fib::{FibKind, extension_price, retracement_price, sk};
use crate::ui::chart::series;
use crate::ui::theme;
use degenview_market_core::Timeframe;
use eframe::egui::{Align2, Painter, Pos2, Rect, Stroke, Vec2, pos2, vec2};

/// The dots on the points, and their radius.
const DOT: Rgba = [120, 123, 134, 255];
const DOT_RADIUS: f32 = 4.0;
/// How far (px) the name of a point is from it.
const NAME_GAP: f32 = 15.0;
/// How much larger than the drawing's text an extension's point names are written.
const NAME_SCALE: f32 = 1.6;
/// The space (px) between a box's corner and the note in it.
const NOTE_GAP: f32 = 5.0;
/// The space (px) between a level's end and its percentage.
const LABEL_GAP: f32 = 4.0;
/// A box that marks a long setup and one that marks a short one.
const LONG: Rgba = [0, 160, 0, 255];
const SHORT: Rgba = [179, 0, 0, 255];

/// A text of the drawing: where it is, which of its corners is there, and how it is written.
struct Words {
    at: Pos2,
    align: Align2,
    text: String,
    /// `None` is the theme's text colour.
    color: Option<Rgba>,
    scale: f32,
}

/// The helper lines of one box: shown while the pointer is over `area`, or while the drawing is
/// selected.
struct Helpers {
    area: Rect,
    lines: Vec<Styled>,
    words: Vec<Words>,
}

/// What an SK drawing paints besides its lines, box and points.
#[derive(Default)]
pub(super) struct Extras {
    /// The box on top first: only one shows its helpers under the pointer.
    helpers: Vec<Helpers>,
    words: Vec<Words>,
}

/// The way a point's name is moved off it when nothing else says where.
const ASIDE: Vec2 = vec2(
    std::f32::consts::FRAC_1_SQRT_2,
    -std::f32::consts::FRAC_1_SQRT_2,
);

/// One drawing being built.
struct Sketch<'a> {
    screen: Screen,
    extras: Extras,
    style: &'a DrawingStyle,
    fib: FibStyle,
    proj: &'a Projection<'a>,
    /// The timeframe the drawing's note says it was made on.
    drawn_on: Option<Timeframe>,
}

/// A box and its levels.
struct Zone<'a> {
    /// The box's left and right edge.
    span: (f32, f32),
    /// The two levels it lies between.
    edges: [f64; 2],
    /// Filled as a long setup; its note is at the top then, else at the bottom.
    long: bool,
    note: &'a str,
    /// The helper level that shows all the same.
    kept: Option<f64>,
    levels: Vec<FibLevel>,
}

fn same_level(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-4
}

/// Builds the screen shape of an SK drawing; `None` for another kind.
pub(super) fn project(
    kind: FibKind,
    points: &[Anchor],
    style: &DrawingStyle,
    text: &str,
    proj: &Projection,
    anchors: &[Pos2],
) -> Option<Screen> {
    if points.len() != kind.points() || anchors.len() != kind.points() {
        return None;
    }
    let mut sketch = Sketch {
        screen: Screen::empty(),
        extras: Extras::default(),
        style,
        fib: fib_style(kind.tool(), style),
        proj,
        drawn_on: sk::drawn_on(text),
    };
    match (kind, points, anchors) {
        (FibKind::SkRetracement, [r1, r2], [at1, at2]) => {
            sketch.retracement(*r1, *r2, text, true);
            sketch.point(*at1, "R1", *at2 - *at1, 1.0);
            sketch.point(*at2, "R2", *at1 - *at2, 1.0);
        }
        (FibKind::SkExtension | FibKind::SkExtensionPlus, [zero, a, b], [at0, at_a, at_b]) => {
            sketch.screen.lines.push(vec![*at0, *at_a]);
            sketch.point(*at0, "0", away(*at0, &[*at_a]), NAME_SCALE);
            if a == b {
                // Point A is still on the pointer: what comes after it stands there as well.
                sketch.point(*at_a, "A", away(*at_a, &[*at0]), NAME_SCALE);
            } else {
                // Under the extension, so that B can be judged by it while it is placed.
                if kind == FibKind::SkExtensionPlus {
                    sketch.retracement(*zero, *a, sk::note_timeframe(text), false);
                }
                sketch.screen.lines.push(vec![*at_a, *at_b]);
                sketch.point(*at_a, "A", away(*at_a, &[*at0, *at_b]), NAME_SCALE);
                sketch.point(*at_b, "B", away(*at_b, &[*at_a]), NAME_SCALE);
                sketch.extension([*zero, *a, *b], *at_b, text);
            }
        }
        _ => return None,
    }
    let Sketch {
        mut screen, extras, ..
    } = sketch;
    screen.handles = vertex_handles(anchors);
    screen.sk = Some(Box::new(extras));
    screen.finish(style.stroke.width / 2.0 + 24.0)
}

/// The way out of the bend a point makes with its neighbours.
fn away(point: Pos2, neighbours: &[Pos2]) -> Vec2 {
    neighbours
        .iter()
        .map(|other| (point - *other).normalized())
        .fold(Vec2::ZERO, |sum, one| sum + one)
}

impl Sketch<'_> {
    /// A dot with its name, moved off it along `toward`.
    fn point(&mut self, at: Pos2, name: &str, toward: Vec2, scale: f32) {
        self.screen.discs.push((at, DOT_RADIUS, DOT));
        let way = if toward.length() < 1e-3 {
            ASIDE
        } else {
            toward.normalized()
        };
        self.extras.words.push(Words {
            at: at + way * NAME_GAP,
            align: Align2::CENTER_CENTER,
            text: name.to_owned(),
            color: None,
            scale,
        });
    }

    /// The index of the newest bar the chart draws.
    fn newest(&self) -> f64 {
        self.proj.times.len().saturating_sub(1) as f64
    }

    /// Where a box from bar `start` ends: at the bar that ended it, or in the future.
    fn end_x(&self, start: f64, end: Option<i64>) -> f32 {
        match end {
            Some(time_ms) => self.proj.x(time_ms),
            None => self.proj.x_at_index(sk::open_end(self.newest(), start)),
        }
    }

    /// The bars that say what happened since `time_ms`: the loaded ones, and those before them.
    fn candles(&self, time_ms: i64) -> sk::Candles<'_> {
        sk::Candles {
            past: self.proj.sk_past.since(self.drawn_on, time_ms),
            loaded: self.proj.market,
        }
    }

    /// The retracement of the move `r1` to `r2`, with the line between them when it is a drawing
    /// of its own.
    fn retracement(&mut self, r1: Anchor, r2: Anchor, note: &str, own: bool) {
        let Some(found) = sk::retracement_box(self.candles(r2.time_ms), r1, r2) else {
            return;
        };
        let start = self.proj.times.index_of(r2.time_ms);
        let zone = Zone {
            span: (self.proj.x_at_index(start), self.end_x(start, found.end)),
            edges: sk::RETRACEMENT_BOX,
            // A rise coming back is a chance to buy.
            long: r2.price > r1.price,
            note,
            kept: (!found.reached).then_some(sk::SHALLOW),
            // Within an extension the retracement has the second list.
            levels: if own {
                self.fib.levels.active().copied().collect()
            } else {
                self.fib.second.active().copied().collect()
            },
        };
        let link = (own && self.fib.trend_line).then(|| Styled {
            path: vec![self.proj.point(r1), self.proj.point(r2)],
            color: self.style.stroke.color,
            width: self.style.stroke.width,
            dash: LineDash::Dashed,
        });
        self.zone(zone, link, |ratio| {
            retracement_price(r1.price, r2.price, ratio, false)
        });
    }

    /// The extension's box and point C, once the price has broken out past point A.
    fn extension(&mut self, [zero, a, b]: [Anchor; 3], at_b: Pos2, note: &str) {
        let Some(found) = sk::extension_box(self.candles(a.time_ms), zero, a, b) else {
            return;
        };
        let price = |ratio| extension_price(zero.price, a.price, b.price, ratio, false);
        let start = self.proj.times.index_of(found.start);
        let zone = Zone {
            span: (self.proj.x_at_index(start), self.end_x(start, found.end)),
            edges: sk::EXTENSION_BOX,
            // The target of a rise is where it is sold.
            long: a.price < zero.price,
            note,
            kept: None,
            levels: self.fib.levels.active().copied().collect(),
        };
        self.zone(zone, None, price);
        if let Some(target) = price(sk::POINT_C) {
            let index = (start + sk::POINT_C_BARS).min(self.newest());
            let at = pos2(self.proj.x_at_index(index), self.proj.scale.y(target));
            self.screen.lines.push(vec![at_b, at]);
            self.point(at, "C", away(at, &[at_b]), NAME_SCALE);
        }
    }

    /// A box with its levels, its fill and its note.
    fn zone(&mut self, zone: Zone, link: Option<Styled>, price: impl Fn(f64) -> Option<f64>) {
        let (plot, stroke) = (self.proj.plot, self.style.stroke);
        let y = |ratio: f64| price(ratio).map(|price| self.proj.scale.y(price));
        let (Some(near), Some(far)) = (y(zone.edges[0]), y(zone.edges[1])) else {
            return;
        };
        let (left, right) = zone.span;
        if ![near, far, left, right].iter().all(|side| side.is_finite()) {
            return;
        }
        // A line is only built where it can be seen: an old box can be far wider than the plot.
        let shown = (
            left.max(plot.left() - OFF_PLOT),
            right.min(plot.right() + OFF_PLOT),
        );
        let area = Rect::from_two_pos(pos2(left, near), pos2(right, far));
        let mut helpers = Helpers {
            area,
            lines: Vec::from_iter(link),
            words: Vec::new(),
        };
        let fill = if zone.long { LONG } else { SHORT };
        let alpha = self.style.fill.color[3];
        self.screen
            .bands
            .extend(band_between(plot, zone.span, (near, far), fill, alpha));
        for level in &zone.levels {
            let ratio = f64::from(level.ratio);
            let Some(price) = price(ratio) else {
                continue;
            };
            let y = self.proj.scale.y(price);
            if !y.is_finite() || shown.0 >= shown.1 {
                continue;
            }
            let color = look(level, self.style);
            let line = styled(vec![pos2(shown.0, y), pos2(shown.1, y)], level, color);
            let words = label_text(self.proj, &self.fib, ratio, Some(price)).map(|text| Words {
                at: pos2(right + LABEL_GAP, y),
                align: Align2::LEFT_CENTER,
                text,
                color: Some(color),
                scale: 1.0,
            });
            let always = level.dash == LineDash::Solid
                || zone.kept.is_some_and(|kept| same_level(kept, ratio));
            if always {
                self.screen.styled.push(line);
                self.extras.words.extend(words);
            } else {
                helpers.lines.push(line);
                helpers.words.extend(words);
            }
        }
        for x in [left, right] {
            if x >= plot.left() - OFF_PLOT && x <= plot.right() + OFF_PLOT {
                self.screen.styled.push(Styled {
                    path: vec![pos2(x, near), pos2(x, far)],
                    color: stroke.color,
                    width: stroke.width,
                    dash: LineDash::Solid,
                });
            }
        }
        if !zone.note.trim().is_empty() && !self.style.hide_text {
            let (at, align) = if zone.long {
                (
                    area.right_top() + vec2(-NOTE_GAP, NOTE_GAP),
                    Align2::RIGHT_TOP,
                )
            } else {
                (
                    area.right_bottom() - vec2(NOTE_GAP, NOTE_GAP),
                    Align2::RIGHT_BOTTOM,
                )
            };
            self.extras.words.push(Words {
                at,
                align,
                text: zone.note.to_owned(),
                color: Some(self.style.text.color),
                scale: 1.0,
            });
        }
        // What is drawn later is on top.
        self.extras.helpers.insert(0, helpers);
    }
}

/// Paints what a [`Screen`] has no place for.
pub(super) fn paint_extras(
    painter: &Painter,
    extras: &Extras,
    style: &DrawingStyle,
    emphasis: Emphasis,
) {
    for helpers in extras.helpers_shown(emphasis) {
        for line in &helpers.lines {
            stroke_path(
                painter,
                &line.path,
                false,
                Stroke::new(line.width, series::color(line.color)),
                line.dash,
            );
        }
        for words in &helpers.words {
            write(painter, words, style);
        }
    }
    for words in &extras.words {
        write(painter, words, style);
    }
}

impl Extras {
    /// The boxes whose helpers show: every one of a selected drawing, else the one under the
    /// pointer. A drawing still being placed shows none.
    fn helpers_shown(&self, emphasis: Emphasis) -> impl Iterator<Item = &Helpers> {
        let selected = emphasis.selected && emphasis.halo;
        let draft = emphasis.selected && !emphasis.halo;
        let under = emphasis.pointer.filter(|_| !draft).and_then(|at| {
            self.helpers
                .iter()
                .position(|helpers| helpers.area.contains(at))
        });
        self.helpers
            .iter()
            .enumerate()
            .filter(move |(index, _)| selected || under == Some(*index))
            .map(|(_, helpers)| helpers)
    }
}

fn write(painter: &Painter, words: &Words, style: &DrawingStyle) {
    let mut text = style.text;
    text.size *= words.scale;
    let color = words.color.map_or_else(theme::text_primary, series::color);
    let galley = text_galley(painter, &words.text, &text, f32::INFINITY);
    let rect = words.align.anchor_size(words.at, galley.size());
    let origin = rect.min - galley.rect.min.to_vec2();
    painter.add(
        eframe::egui::epaint::TextShape::new(origin, galley, color).with_override_text_color(color),
    );
}

#[cfg(test)]
impl Extras {
    pub(super) fn texts(&self) -> Vec<&str> {
        self.words.iter().map(|words| words.text.as_str()).collect()
    }

    /// How many helper lines show.
    pub(super) fn helper_count(&self, emphasis: Emphasis) -> usize {
        self.helpers_shown(emphasis)
            .map(|helpers| helpers.lines.len())
            .sum()
    }
}
