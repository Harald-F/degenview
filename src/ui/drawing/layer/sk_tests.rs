//! The SK tools projected onto the plot of `line_tests`: 100 px per bar (bar `i` is centred on
//! x = 50 + 100 i) and y = (120 − price) × 10.

use super::draw::Emphasis;
use super::line_tests::{at, bars, near, projection, scale};
use super::shape::Screen;
use super::*;
use crate::model::chart::kind::LineDash;
use crate::model::fib::sk_past::{Past, Stretch};
use degenview_market_core::Timeframe;
use eframe::egui::pos2;

fn built(tool: Tool, anchors: &[Anchor], text: &str, closes: &[f64]) -> Screen {
    let mut drawing = Drawing::build(tool, 1, anchors, tool.default_style()).expect("built");
    drawing.set_text(text);
    let data = bars(closes);
    let scale = scale(false);
    shape::build(&drawing, &projection(&data, &scale)).expect("projected")
}

/// The left and right end and the height of every level line that always shows.
fn levels(screen: &Screen) -> Vec<(f32, f32, f32)> {
    screen
        .styled
        .iter()
        .filter(|line| line.path[0].y == line.path[1].y)
        .map(|line| (line.path[0].x, line.path[1].x, line.path[0].y.round()))
        .collect()
}

fn texts(screen: &Screen) -> Vec<&str> {
    screen.sk.as_ref().expect("an SK drawing").texts()
}

fn helpers(screen: &Screen, emphasis: Emphasis) -> usize {
    screen.sk.as_ref().unwrap().helper_count(emphasis)
}

#[test]
fn a_retracement_draws_its_box_up_to_the_breakout_and_the_38_until_it_was_reached() {
    // From 90 to 110: 50 % is 100 (y = 200), 66.7 % 96.66 (y = 233), 38.2 % 102.36 (y = 176).
    let points = [at(0, 90.0), at(1, 110.0)];
    // The bars reach 1 above and below their close, so bar 4 is the first past 110.
    let screen = built(
        Tool::SkRetracement,
        &points,
        "W - BC",
        &[90.0, 109.0, 105.0, 104.0, 112.0, 90.0],
    );
    assert_eq!(
        levels(&screen),
        [
            (150.0, 450.0, 176.0),
            (150.0, 450.0, 200.0),
            (150.0, 450.0, 233.0)
        ]
    );
    assert_eq!(screen.bands.len(), 1);
    assert_eq!(texts(&screen), ["W - BC", "R1", "R2"]);

    let reached = built(
        Tool::SkRetracement,
        &points,
        "",
        &[90.0, 109.0, 100.0, 104.0, 112.0],
    );
    assert_eq!(levels(&reached).len(), 2, "38.2 % has done its work");
    // A rise is filled green and a fall red.
    let fall = built(
        Tool::SkRetracement,
        &[at(0, 110.0), at(1, 90.0)],
        "",
        &[110.0, 91.0, 95.0],
    );
    assert!(screen.bands[0].color[1] > screen.bands[0].color[0]);
    assert!(fall.bands[0].color[0] > fall.bands[0].color[1]);
}

#[test]
fn helper_lines_show_under_the_pointer_and_while_selected_only() {
    let screen = built(
        Tool::SkRetracement,
        &[at(0, 90.0), at(1, 110.0)],
        "",
        &[90.0, 109.0, 100.0, 104.0, 112.0],
    );
    let none = Emphasis::default();
    assert_eq!(helpers(&screen, none), 0);
    let over = |x, y| Emphasis {
        pointer: Some(pos2(x, y)),
        ..none
    };
    // The line between the points and 38.2, 55.9, 61.8 and 78.6 %.
    assert_eq!(helpers(&screen, over(300.0, 215.0)), 5);
    assert_eq!(helpers(&screen, over(300.0, 300.0)), 0, "below the box");
    let selected = Emphasis {
        selected: true,
        halo: true,
        ..none
    };
    assert_eq!(helpers(&screen, selected), 5);
    let placing = Emphasis {
        selected: true,
        ..over(300.0, 215.0)
    };
    assert_eq!(helpers(&screen, placing), 0);

    // A helper made solid stays in sight.
    let mut style = Tool::SkRetracement.default_style();
    style.fib.as_mut().unwrap().levels.as_mut_slice()[3].dash = LineDash::Solid;
    let drawing =
        Drawing::build(Tool::SkRetracement, 1, &[at(0, 90.0), at(1, 110.0)], style).unwrap();
    let data = bars(&[90.0, 109.0, 100.0, 104.0, 112.0]);
    let scale = scale(false);
    let screen = shape::build(&drawing, &projection(&data, &scale)).unwrap();
    assert_eq!(levels(&screen).len(), 3);
}

#[test]
fn an_extension_shows_its_box_and_point_c_from_the_breakout_on() {
    // 90 to 96, back to 94: 161.8 % is 103.708 (y = 163), 200 % 106 (y = 140), 180.9 % 104.854.
    let points = [at(0, 90.0), at(1, 96.0), at(2, 94.0)];
    let before = built(
        Tool::SkExtension,
        &points,
        "D - ZB",
        &[90.0, 95.0, 95.0, 95.0],
    );
    assert!(before.styled.is_empty() && before.bands.is_empty());
    assert_eq!(texts(&before), ["0", "A", "B"]);

    let closes = [90.0, 95.0, 95.0, 97.0, 98.0, 99.0, 100.0];
    let after = built(Tool::SkExtension, &points, "D - ZB", &closes);
    let drawn = levels(&after);
    assert_eq!(drawn.len(), 2);
    assert!(drawn.iter().all(|line| line.0 == 350.0), "from bar 3");
    assert_eq!((drawn[0].2, drawn[1].2), (163.0, 140.0));
    assert!(texts(&after).contains(&"C"));
    let to_c = after.lines.last().unwrap();
    assert!(near(to_c[1], pos2(650.0, 151.46)), "{to_c:?}");
    // The target of a rise is red.
    assert!(after.bands[0].color[0] > after.bands[0].color[1]);
}

#[test]
fn an_extension_plus_has_both_boxes_and_the_retracement_before_b_is_placed() {
    let closes = [90.0, 95.0, 95.0, 97.0, 98.0, 99.0, 100.0];
    let points = [at(0, 90.0), at(1, 96.0), at(2, 94.0)];
    let screen = built(Tool::SkExtensionPlus, &points, "D - ZB", &closes);
    assert_eq!(screen.bands.len(), 2);
    let texts = texts(&screen);
    assert!(texts.contains(&"D") && texts.contains(&"D - ZB"));
    assert!(!texts.contains(&"R1"), "0 and A stand for them");

    // While A is on the pointer there is one line; once it is placed, the first box as well.
    let preview = |anchors: &[Anchor]| {
        let drawing = Drawing::Shape {
            id: 0,
            geometry: Geometry::preview(Tool::SkExtensionPlus, anchors).unwrap(),
            style: Tool::SkExtensionPlus.default_style(),
            text: String::new(),
            locked: false,
            hidden: false,
            visibility: Default::default(),
            filing: Default::default(),
        };
        let data = bars(&[90.0, 95.0, 95.0, 95.0]);
        let scale = scale(false);
        shape::build(&drawing, &projection(&data, &scale)).unwrap()
    };
    let first = preview(&points[..2]);
    assert!(first.bands.is_empty() && first.lines.len() == 1);
    assert_eq!(preview(&points).bands.len(), 1);
}

#[test]
fn a_drawing_older_than_the_bars_shows_its_boxes_once_its_past_is_known() {
    // Bars -10 to -1 are known apart from the chart's own, which begin at bar 0.
    let points = [at(-9, 90.0), at(-5, 96.0), at(-3, 94.0)];
    let drawing = |tool: Tool, count: usize| {
        let mut drawing = Drawing::build(tool, 1, &points[..count], tool.default_style()).unwrap();
        drawing.set_text("M1 - ZB");
        drawing
    };
    let shown = |drawing: &Drawing, before: &[f64], closes: &[f64]| {
        let mut past = bars(before);
        for bar in &mut past {
            bar.open_time -= 10 * 60_000;
        }
        let past = Past::new(
            1,
            vec![Stretch {
                timeframe: Timeframe::MINUTE_1,
                bars: past,
            }],
        );
        let data = bars(closes);
        let scale = scale(false);
        let proj = Projection {
            sk_past: &past,
            ..projection(&data, &scale)
        };
        shape::build(drawing, &proj).unwrap()
    };
    let quiet = [95.0; 10];
    let mut broken = quiet;
    broken[7] = 97.0;

    // Nothing has passed 96 yet: the retracement still runs, from bar -5 on.
    let retracement = drawing(Tool::SkRetracement, 2);
    let open = shown(&retracement, &quiet[..], &[94.0, 94.0]);
    assert_eq!(open.bands.len(), 1);
    // It ended at bar -3, left of what is loaded.
    let ended = shown(&retracement, &broken, &[94.0, 94.0]);
    assert!(levels(&ended).iter().all(|line| line.1 == -250.0));

    // The extension's box began there and goes on over the loaded bars.
    let extension = drawing(Tool::SkExtension, 3);
    assert!(shown(&extension, &quiet, &[94.0, 94.0]).bands.is_empty());
    let running = shown(&extension, &broken, &[94.0, 94.0]);
    assert_eq!(running.bands.len(), 1);
    assert!(levels(&running).iter().all(|line| line.1 > 1_000.0));
}

#[test]
fn a_drawing_older_than_the_bars_keeps_its_lines_and_shows_no_box() {
    let points = [at(-9, 90.0), at(-5, 96.0), at(2, 94.0)];
    let screen = built(Tool::SkExtensionPlus, &points, "", &[95.0, 95.0, 97.0]);
    assert!(screen.bands.is_empty() && screen.styled.is_empty());
    assert_eq!(screen.lines.len(), 2);
}
