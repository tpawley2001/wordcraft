//! Bubble charts (`c:bubbleChart`, ECMA-376 Part 1 §21.2.2.20), ported from
//! storytold/wordcraft#5948: a circle per point, sized as Word sizes bubbles, negative bubbles
//! white with an outline, and every bubble kept inside the plot area.

use super::tests::{space, texts, theme};
use super::*;

// Bubble charts (#5941). The sizes are Word's, measured in Word for Microsoft 365 from charts of
// known data: the largest bubble's diameter is `L * 3s / (3s + 1000)`, with `s` the
// `c:bubbleScale` and `L` the short side of the chart less 10 pt (no title or legend). Other
// bubbles scale from the largest size of the chart: by area (`sqrt`) or, with
// `c:sizeRepresents="w"`, by width.

/// A bubble series: `c:xVal`, `c:yVal` and, when given, `c:bubbleSize`, as literals.
fn bser(i: usize, color: &str, xs: &[&str], ys: &[&str], sizes: Option<&[&str]>) -> String {
    let lit = |tag: &str, vals: &[&str]| {
        let pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
        format!(r#"<c:{tag}><c:numLit><c:ptCount val="{}"/>{pts}</c:numLit></c:{tag}>"#, vals.len())
    };
    let sizes = sizes.map_or(String::new(), |s| lit("bubbleSize", s));
    format!(
        r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:spPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></c:spPr>{}{}{sizes}</c:ser>"#,
        lit("xVal", xs),
        lit("yVal", ys)
    )
}

/// A bubble chart of `w` x `h` points, both axes fixed at 0..4, with `extra` after the series.
fn bubble_chart(sers: &[String], extra: &str, w: f32, h: f32) -> Vec<GraphicItem> {
    let ax = |id: u32, pos: &str| {
        format!(
            r#"<c:valAx><c:axId val="{id}"/><c:scaling><c:orientation val="minMax"/><c:max val="4"/><c:min val="0"/></c:scaling><c:delete val="0"/><c:axPos val="{pos}"/></c:valAx>"#
        )
    };
    let plot = format!(
        r#"<c:bubbleChart><c:varyColors val="0"/>{}{extra}<c:axId val="1"/><c:axId val="2"/></c:bubbleChart>{}{}"#,
        sers.concat(),
        ax(1, "b"),
        ax(2, "l")
    );
    chart_items(&space(&plot), &theme(), w, h)
}

/// Circles filled with `col`: (centre x, centre y, diameter), in drawing order.
fn bubbles(items: &[GraphicItem], col: Rgb) -> Vec<(f32, f32, f32)> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Shape { rect: [x, y, w, h], kind: ShapeKind::Ellipse, fill: Some(c), .. } if *c == col => {
                assert!((w - h).abs() < 1e-3, "a bubble is round: {w} x {h}");
                Some((x + w / 2.0, y + h / 2.0, *w))
            }
            _ => None,
        })
        .collect()
}

/// Word's largest bubble diameter for a chart of `w` x `h` with no title or legend.
fn word_d_max(w: f32, h: f32, scale: f32) -> f32 {
    (w.min(h) - 10.0) * 3.0 * scale / (3.0 * scale + 1000.0)
}

/// Bubbles in order of their centre's x.
fn by_x(mut b: Vec<(f32, f32, f32)>) -> Vec<(f32, f32, f32)> {
    b.sort_by(|p, q| p.0.total_cmp(&q.0));
    b
}

const RED: Rgb = Rgb(0xFF, 0, 0);
const BLUE: Rgb = Rgb(0, 0, 0xFF);

/// Three red bubbles at x = 1, 2, 3 (y = 2) with sizes 1, 4 and 16.
fn three() -> Vec<String> {
    vec![bser(0, "FF0000", &["1", "2", "3"], &["2", "2", "2"], Some(&["1", "4", "16"]))]
}

/// The diameter of the largest red bubble, if any.
fn largest(items: &[GraphicItem]) -> Option<f32> {
    bubbles(items, RED).iter().map(|b| b.2).reduce(f32::max)
}

#[test]
fn bubble_charts_draw_a_circle_per_point_sized_by_area() {
    let items = bubble_chart(&three(), "", 432.0, 252.0);
    assert!(!texts(&items).iter().any(|t| t.contains("not supported")), "{:?}", texts(&items));
    let b = by_x(bubbles(&items, RED));
    assert_eq!(b.len(), 3, "a bubble per point: {items:?}");
    // Word, 432 x 252, scale 100: 13.96, 27.92 and 55.84 pt across.
    let d_max = word_d_max(432.0, 252.0, 100.0);
    assert!((b[2].2 - d_max).abs() < 0.1, "largest bubble {} vs Word's {d_max}", b[2].2);
    assert!((b[1].2 - d_max / 2.0).abs() < 0.1 && (b[0].2 - d_max / 4.0).abs() < 0.1, "area grows with size: {b:?}");
    // Centres on the scatter positions: one height, evenly spaced along x.
    assert!(b.iter().all(|p| (p.1 - b[0].1).abs() < 1e-3), "{b:?}");
    assert!(((b[1].0 - b[0].0) - (b[2].0 - b[1].0)).abs() < 1e-3 && b[1].0 > b[0].0, "{b:?}");
}

#[test]
fn bubble_size_is_relative_to_the_largest_of_the_chart() {
    let small = bser(0, "FF0000", &["1", "2"], &["1", "1"], Some(&["1", "4"]));
    let big = bser(1, "0000FF", &["1", "2"], &["3", "3"], Some(&["16", "64"]));
    let items = bubble_chart(&[small, big], "", 432.0, 252.0);
    let d_max = word_d_max(432.0, 252.0, 100.0);
    let r = by_x(bubbles(&items, RED));
    let b = by_x(bubbles(&items, BLUE));
    assert_eq!((r.len(), b.len()), (2, 2), "{items:?}");
    assert!((b[1].2 - d_max).abs() < 0.1, "{b:?}");
    assert!((r[0].2 - d_max / 8.0).abs() < 0.1, "size 1 of 64 across both series: {r:?}");
    // The same bubbles at ten times the sizes.
    let tens = bser(0, "FF0000", &["1", "2", "3"], &["2", "2", "2"], Some(&["10", "40", "160"]));
    let t = by_x(bubbles(&bubble_chart(&[tens], "", 432.0, 252.0), RED));
    assert!((t[0].2 - d_max / 4.0).abs() < 0.1 && (t[2].2 - d_max).abs() < 0.1, "{t:?}");
}

#[test]
fn bubble_scale_and_size_represents_follow_word() {
    let at = |extra: &str| largest(&bubble_chart(&three(), extra, 432.0, 252.0));
    // Word: 31.56, 90.75 and 114.63 pt. The scale isn't linear.
    for scale in [50.0, 200.0, 300.0] {
        let d = at(&format!(r#"<c:bubbleScale val="{scale}"/>"#)).unwrap_or_default();
        assert!((d - word_d_max(432.0, 252.0, scale)).abs() < 0.1, "scale {scale}: {d}");
    }
    // ISO/IEC 29500-4:2016 also allows a percent.
    let pct = at(r#"<c:bubbleScale val="150%"/>"#).unwrap_or_default();
    assert!((pct - word_d_max(432.0, 252.0, 150.0)).abs() < 0.1, "150%: {pct}");
    // Out of range clamps to 0..300, and 0 draws no bubbles.
    let huge = at(r#"<c:bubbleScale val="99999"/>"#).unwrap_or_default();
    assert!((huge - word_d_max(432.0, 252.0, 300.0)).abs() < 0.1, "{huge}");
    assert_eq!(at(r#"<c:bubbleScale val="0"/>"#), None);

    let w = by_x(bubbles(&bubble_chart(&three(), r#"<c:sizeRepresents val="w"/>"#, 432.0, 252.0), RED));
    let d_max = word_d_max(432.0, 252.0, 100.0);
    assert_eq!(w.len(), 3, "{w:?}");
    assert!(
        (w[2].2 - d_max).abs() < 0.1 && (w[1].2 - d_max / 4.0).abs() < 0.1 && (w[0].2 - d_max / 16.0).abs() < 0.1,
        "width grows with size: {w:?}"
    );
}

#[test]
fn bubble_size_follows_the_charts_short_side() {
    // Word: 43.84 pt (600 x 200), 55.38 (250 x 450), 66.92 (300 x 300), 113.08 (700 x 500).
    for (w, h) in [(600.0, 200.0), (250.0, 450.0), (300.0, 300.0), (700.0, 500.0)] {
        let d = largest(&bubble_chart(&three(), "", w, h)).unwrap_or_default();
        assert!((d - word_d_max(w, h, 100.0)).abs() < 0.1, "{w} x {h}: {d}");
    }
}

#[test]
fn zero_and_negative_bubbles() {
    let s = || vec![bser(0, "FF0000", &["1", "2", "3"], &["2", "2", "2"], Some(&["0", "-4", "16"]))];
    let ellipses = |items: &[GraphicItem]| -> Vec<f32> {
        items
            .iter()
            .filter_map(|it| match it {
                GraphicItem::Shape { rect: [_, _, w, _], kind: ShapeKind::Ellipse, .. } => Some(*w),
                _ => None,
            })
            .collect()
    };
    let off = ellipses(&bubble_chart(&s(), r#"<c:showNegBubbles val="0"/>"#, 432.0, 252.0));
    assert_eq!(off.len(), 1, "size 0 and negative sizes aren't drawn: {off:?}");
    // When shown, a negative bubble is drawn at its size's magnitude. An empty
    // `c:showNegBubbles` means true (CT_Boolean's default).
    let d_max = word_d_max(432.0, 252.0, 100.0);
    for extra in [r#"<c:showNegBubbles val="1"/>"#, "<c:showNegBubbles/>"] {
        let all = ellipses(&bubble_chart(&s(), extra, 432.0, 252.0));
        assert_eq!(all.len(), 2, "{extra}: {all:?}");
        assert!(all.iter().any(|d| (d - d_max / 2.0).abs() < 0.1), "{extra}: {all:?}");
    }
}

/// Every bubble in drawing order: (centre x, fill, outline colour, outline width).
fn bubble_paint(items: &[GraphicItem]) -> Vec<(f32, Option<Rgb>, Option<Rgb>, f32)> {
    let mut b: Vec<_> = items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Shape { rect: [x, _, w, _], kind: ShapeKind::Ellipse, fill, stroke, stroke_width } => {
                Some((x + w / 2.0, *fill, *stroke, *stroke_width))
            }
            _ => None,
        })
        .collect();
    b.sort_by(|p, q| p.0.total_cmp(&q.0));
    b
}

/// The series' `c:spPr` with a 1.5 pt `a:ln` of `rgb` after its fill.
fn with_series_line(ser: &str, rgb: &str) -> String {
    ser.replacen(
        "</a:solidFill></c:spPr>",
        &format!(r#"</a:solidFill><a:ln w="19050"><a:solidFill><a:srgbClr val="{rgb}"/></a:solidFill></a:ln></c:spPr>"#),
        1,
    )
}

/// A `c:dPt` for point `idx` with a line: of `rgb`, or `a:noFill` when `None`.
fn dpt_line(idx: usize, rgb: Option<&str>) -> String {
    let ln = rgb.map_or("<a:noFill/>".to_string(), |c| format!(r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#));
    format!(r#"<c:dPt><c:idx val="{idx}"/><c:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:ln w="38100">{ln}</a:ln></c:spPr></c:dPt>"#)
}

#[test]
fn negative_bubbles_are_white_with_an_outline() {
    // Word (measured): a shown negative bubble is filled white, whatever the series' colour, and
    // outlined in the point's line colour, else the series', else black. Office always inverts
    // negative bubbles (MS-OI29500 §21.2.2.86), whatever `c:invertIfNegative` says.
    let ser = bser(0, "FF0000", &["1", "2", "3"], &["2", "2", "2"], Some(&["4", "-4", "16"]));
    let shown = r#"<c:showNegBubbles val="1"/>"#;
    let plain = bubble_paint(&bubble_chart(std::slice::from_ref(&ser), shown, 432.0, 252.0));
    assert_eq!(plain.len(), 3, "{plain:?}");
    assert_eq!((plain[1].1, plain[1].2), (Some(Rgb::WHITE), Some(Rgb::BLACK)), "the negative bubble: {plain:?}");
    assert!((plain[1].3 - 0.25).abs() < 1e-3, "{plain:?}");
    assert!(plain[0].2.is_none() && plain[2].2.is_none(), "positive bubbles with no line have no outline: {plain:?}");
    assert_eq!((plain[0].1, plain[2].1), (Some(RED), Some(RED)));

    // A series line outlines every bubble, the negative one included.
    let red_line = bubble_paint(&bubble_chart(&[with_series_line(&ser, "CC2222")], shown, 432.0, 252.0));
    let line = Some(Rgb(0xCC, 0x22, 0x22));
    assert!(red_line.iter().all(|b| b.2 == line && (b.3 - 0.25).abs() < 1e-3), "{red_line:?}");
    assert_eq!(red_line[1].1, Some(Rgb::WHITE));

    // A point's own line wins, drawn 0.25 pt whatever its width (3 pt here); its `a:noFill`
    // turns the series line off for that point.
    let points = format!("{}{}<c:xVal>", dpt_line(0, None), dpt_line(1, Some("202060")));
    let own = with_series_line(&ser, "CC2222").replacen("<c:xVal>", &points, 1);
    let own = bubble_paint(&bubble_chart(&[own], shown, 432.0, 252.0));
    assert_eq!(own[0].2, None, "point 0 turns its line off: {own:?}");
    assert_eq!((own[1].1, own[1].2), (Some(Rgb::WHITE), Some(Rgb(0x20, 0x20, 0x60))), "{own:?}");
    assert!((own[1].3 - 0.25).abs() < 1e-3, "{own:?}");
    assert_eq!(own[2].2, line, "point 2 keeps the series line: {own:?}");
}

#[test]
fn bubble_points_take_their_own_colour() {
    let dpt = r#"<c:dPt><c:idx val="1"/><c:spPr><a:solidFill><a:srgbClr val="0000FF"/></a:solidFill></c:spPr></c:dPt><c:xVal>"#;
    let s = three().concat().replacen("<c:xVal>", dpt, 1);
    let items = bubble_chart(&[s], "", 432.0, 252.0);
    assert_eq!((bubbles(&items, RED).len(), bubbles(&items, BLUE).len()), (2, 1), "{items:?}");
}

#[test]
fn bubble_data_labels_show_the_values() {
    let s = bser(0, "FF0000", &["1", "2", "3"], &["1.5", "2.5", "3.5"], Some(&["1", "4", "16"]));
    let items = bubble_chart(&[s], r#"<c:dLbls><c:showVal val="1"/></c:dLbls>"#, 432.0, 252.0);
    for v in ["1.5", "2.5", "3.5"] {
        assert!(texts(&items).contains(&v), "label {v}: {:?}", texts(&items));
    }
}

#[test]
fn hostile_bubble_sizes_never_panic() {
    let cases: [&[&str]; 4] =
        [&["NaN", "inf", "-inf", "1"], &["1e308", "1e308", "1", "0"], &["-1e308", "x", "", "5"], &["1e-308", "4.9e-324", "0", "-0"]];
    let extras = ["", r#"<c:bubbleScale val="300"/><c:showNegBubbles val="1"/>"#, r#"<c:bubbleScale val="-5"/><c:sizeRepresents val="w"/>"#];
    for sizes in cases {
        let s = bser(0, "FF0000", &["1", "2", "3", "1e308"], &["2", "2", "NaN", "2"], Some(sizes));
        for extra in extras {
            for (w, h) in [(432.0, 252.0), (5.0, 5.0), (1e6, 1e6)] {
                for it in bubble_chart(std::slice::from_ref(&s), extra, w, h) {
                    if let GraphicItem::Shape { rect, .. } = it {
                        assert!(rect.iter().all(|v| v.is_finite()), "{sizes:?} {extra}: {rect:?}");
                        let inside = rect[0] >= -0.01 && rect[1] >= -0.01 && rect[0] + rect[2] <= w + 0.01 && rect[1] + rect[3] <= h + 0.01;
                        assert!(inside, "{sizes:?} {extra}: {rect:?} outside the {w} x {h} chart");
                    }
                }
            }
        }
    }
    // No `c:bubbleSize` at all, and a series with no points.
    let bare = bser(0, "FF0000", &["1", "2"], &["2", "3"], None);
    let _ = bubble_chart(&[bare, bser(1, "0000FF", &[], &[], Some(&[]))], "", 432.0, 252.0);
}

// Bubbles stay in the plot area (#5948 review). Measured in Word: automatic axes are widened so
// every bubble fits (x 1..3 with sizes 1, 4, 16 at 432 x 252 gets x 0..3.5, y 2..4 gets 0..5;
// the largest bubble at y = 10 gets y -2..12), and a bubble that crosses a fixed axis end is
// clipped to the plot area. A point outside a fixed axis range isn't drawn.

/// A bubble chart of `w` x `h` points with automatic axes (no `c:min` / `c:max`).
fn auto_bubble_chart(sers: &[String], extra: &str, w: f32, h: f32) -> Vec<GraphicItem> {
    let ax = |id: u32, pos: &str| {
        format!(
            r#"<c:valAx><c:axId val="{id}"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="{pos}"/></c:valAx>"#
        )
    };
    let plot = format!(
        r#"<c:bubbleChart><c:varyColors val="0"/>{}{extra}<c:axId val="1"/><c:axId val="2"/></c:bubbleChart>{}{}"#,
        sers.concat(),
        ax(1, "b"),
        ax(2, "l")
    );
    chart_items(&space(&plot), &theme(), w, h)
}

/// The plot area's box [left, top, right, bottom], from the axis lines (x axis along the bottom,
/// y axis down the left).
fn plot_box(items: &[GraphicItem]) -> [f32; 4] {
    let lines: Vec<(f32, f32, f32, f32)> = items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, stroke: Some(c), .. } if *c == AXIS => match segs.as_slice() {
                [PathSeg::Move(x0, y0), PathSeg::Line(x1, y1)] => Some((*x0, *y0, *x1, *y1)),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let x_axis = lines.iter().find(|l| l.1 == l.3).expect("an x axis line");
    let y_axis = lines.iter().find(|l| l.0 == l.2).expect("a y axis line");
    [x_axis.0, y_axis.1.min(y_axis.3), x_axis.2, x_axis.1]
}

/// The box [left, top, right, bottom] of each thing painted in `col`: whole bubbles (ellipses)
/// and clipped ones (paths).
fn painted(items: &[GraphicItem], col: Rgb) -> Vec<[f32; 4]> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Shape { rect: [x, y, w, h], kind: ShapeKind::Ellipse, fill: Some(c), .. } if *c == col => Some([*x, *y, x + w, y + h]),
            GraphicItem::Path { segs, fill: Some(c), .. } if *c == col => {
                let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
                for s in segs {
                    let pts = match *s {
                        PathSeg::Move(x, y) | PathSeg::Line(x, y) => vec![(x, y)],
                        PathSeg::Cubic(a, b, c, d, e, f) => vec![(a, b), (c, d), (e, f)],
                        PathSeg::Close => vec![],
                    };
                    for (x, y) in pts {
                        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                    }
                }
                Some(b)
            }
            _ => None,
        })
        .collect()
}

/// Asserts every red and blue bubble lies inside the plot area and the `w` x `h` chart; returns
/// how many there are.
fn assert_bubbles_inside(items: &[GraphicItem], w: f32, h: f32, what: &str) -> usize {
    const EPS: f32 = 0.01;
    let p = plot_box(items);
    let all: Vec<[f32; 4]> = painted(items, RED).into_iter().chain(painted(items, BLUE)).collect();
    for b in &all {
        assert!(b[0] >= -EPS && b[1] >= -EPS && b[2] <= w + EPS && b[3] <= h + EPS, "{what}: bubble {b:?} outside the {w} x {h} chart");
        assert!(
            b[0] >= p[0] - EPS && b[1] >= p[1] - EPS && b[2] <= p[2] + EPS && b[3] <= p[3] + EPS,
            "{what}: bubble {b:?} outside the plot area {p:?}"
        );
    }
    all.len()
}

/// `ser` without its `c:xVal`: x is then 1, 2, 3...
fn without_x(ser: &str) -> String {
    let start = ser.find("<c:xVal>").expect("bser writes c:xVal");
    let end = ser.find("</c:xVal>").expect("bser writes c:xVal") + "</c:xVal>".len();
    format!("{}{}", &ser[..start], &ser[end..])
}

#[test]
fn bubbles_stay_inside_the_plot_area_on_automatic_axes() {
    let red = |xs: &[&str], ys: &[&str], sizes: &[&str]| bser(0, "FF0000", xs, ys, Some(sizes));
    let cases: [(&str, Vec<String>, usize); 7] = [
        ("default x", vec![without_x(&red(&[], &["2", "3", "4"], &["1", "4", "16"]))], 3),
        ("big at min x", vec![red(&["1", "2", "3"], &["2", "3", "4"], &["16", "4", "1"])], 3),
        ("big at max y", vec![red(&["1", "2", "3"], &["1", "2", "10"], &["1", "4", "16"])], 3),
        ("flat", vec![red(&["1", "2", "3"], &["2", "2", "2"], &["1", "4", "16"])], 3),
        ("negative", vec![red(&["-5", "0", "7"], &["-3", "2", "8"], &["2", "9", "4"])], 3),
        ("single", vec![red(&["3"], &["7"], &["5"])], 1),
        (
            "two series",
            vec![red(&["1", "2", "3"], &["2", "3", "4"], &["1", "4", "16"]), bser(1, "0000FF", &["1.5", "2.5"], &["5", "1"], Some(&["64", "2"]))],
            5,
        ),
    ];
    for (w, h) in [(432.0, 252.0), (600.0, 200.0), (250.0, 450.0), (150.0, 120.0)] {
        for extra in ["", r#"<c:bubbleScale val="200"/>"#, r#"<c:bubbleScale val="300"/>"#] {
            for (name, sers, n) in &cases {
                let what = format!("{name} {extra} {w} x {h}");
                let items = auto_bubble_chart(sers, extra, w, h);
                assert_eq!(assert_bubbles_inside(&items, w, h, &what), *n, "{what}: every bubble drawn");
                // Automatic axes leave room, so the bubbles are whole, not cut.
                assert_eq!(bubbles(&items, RED).len() + bubbles(&items, BLUE).len(), *n, "{what}: cut");
            }
        }
    }
}

#[test]
fn bubbles_are_clipped_to_the_plot_area_on_fixed_axes() {
    // Axes fixed at 0..4: bubbles centred on the corners are cut at the plot's edges, as Word cuts
    // them.
    for (extra, scale) in [("", 100.0), (r#"<c:bubbleScale val="300"/>"#, 300.0)] {
        let s = bser(0, "FF0000", &["0", "4", "2"], &["0", "4", "2"], Some(&["16", "16", "1"]));
        let items = bubble_chart(&[s], extra, 432.0, 252.0);
        assert_eq!(assert_bubbles_inside(&items, 432.0, 252.0, extra), 3, "{extra}");
        let p = plot_box(&items);
        let r = word_d_max(432.0, 252.0, scale) / 2.0;
        let cut = painted(&items, RED);
        // The bottom-left bubble keeps its upper-right quarter, the top-right its lower-left.
        let near = |a: f32, b: f32| (a - b).abs() < 0.1;
        assert!(
            cut.iter().any(|b| near(b[0], p[0]) && near(b[3], p[3]) && near(b[2], p[0] + r) && near(b[1], p[3] - r)),
            "{extra}: {cut:?} in {p:?}"
        );
        assert!(
            cut.iter().any(|b| near(b[2], p[2]) && near(b[1], p[1]) && near(b[0], p[2] - r) && near(b[3], p[1] + r)),
            "{extra}: {cut:?} in {p:?}"
        );
        // The middle one is whole.
        assert_eq!(bubbles(&items, RED).len(), 1, "{extra}");
    }
    // A point outside the fixed range isn't drawn, even when its bubble would reach in.
    let out = bser(0, "FF0000", &["5", "2"], &["2", "2"], Some(&["16", "1"]));
    let items = bubble_chart(&[out], "", 432.0, 252.0);
    assert_eq!(painted(&items, RED).len(), 1, "{items:?}");
}

#[test]
fn points_with_no_x_or_y_dont_size_the_others() {
    // Word: a size-64 point with no y (or no x) isn't drawn, and the other bubbles keep the sizes
    // they have without it (13.96, 27.92 and 55.84 pt at 432 x 252).
    let base = bser(0, "FF0000", &["1", "2", "3", "3.5"], &["2", "2", "2", "3"], Some(&["1", "4", "16", "64"]));
    let no_y = base.replacen(r#"<c:pt idx="3"><c:v>3</c:v></c:pt>"#, "", 1);
    let no_x = base.replacen(r#"<c:pt idx="3"><c:v>3.5</c:v></c:pt>"#, "", 1);
    let d_max = word_d_max(432.0, 252.0, 100.0);
    for (what, s) in [("no y", no_y), ("no x", no_x)] {
        assert_ne!(s, base, "{what}: the point was removed");
        let b = by_x(bubbles(&bubble_chart(&[s], "", 432.0, 252.0), RED));
        assert_eq!(b.len(), 3, "{what}: {b:?}");
        assert!((b[2].2 - d_max).abs() < 0.1 && (b[0].2 - d_max / 4.0).abs() < 0.1, "{what}: {b:?}");
    }
}

#[test]
fn bubble_overdraw_is_capped() {
    // 10,000 full-size bubbles at scale 300: what's drawn covers at most BUBBLE_COVER plot areas.
    let n = 10_000;
    let xs: Vec<String> = (0..n).map(|i| (i % 100).to_string()).collect();
    let ys: Vec<String> = (0..n).map(|i| (i / 100).to_string()).collect();
    let (xs, ys): (Vec<&str>, Vec<&str>) = (xs.iter().map(String::as_str).collect(), ys.iter().map(String::as_str).collect());
    let s = bser(0, "FF0000", &xs, &ys, Some(&vec!["1"; n]));
    let items = auto_bubble_chart(&[s], r#"<c:bubbleScale val="300"/>"#, 432.0, 252.0);
    let p = plot_box(&items);
    let drawn = assert_bubbles_inside(&items, 432.0, 252.0, "dense");
    let d = word_d_max(432.0, 252.0, 300.0);
    let cover = drawn as f32 * std::f32::consts::FRAC_PI_4 * d * d / ((p[2] - p[0]) * (p[3] - p[1]));
    assert!(drawn > 0 && drawn < n, "{drawn} of {n} drawn");
    assert!(cover <= BUBBLE_COVER + 1.0, "covers {cover} plot areas");
}
