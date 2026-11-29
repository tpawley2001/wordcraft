use super::errbars::ErrBars;
use super::trendline::Trendline;
use super::{Fill, Rgb};

/// A data label to draw once the chart is: the value at (`x`, `y`), centred there (`inside`, in
/// white on the fill) or just beside it (above, or right of a horizontal bar's end).
pub(super) struct DataLabel {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) text: String,
    pub(super) inside: bool,
}

/// The settings of a `c:dLbls` or `c:dLbl` (ECMA-376 Part 1 §21.2.2.47-49): which parts a label
/// shows, between which separator, in which number format and where. `None` = not said here.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct LabelParts {
    pub(super) ser_name: Option<bool>,
    pub(super) cat_name: Option<bool>,
    pub(super) val: Option<bool>,
    pub(super) percent: Option<bool>,
    pub(super) separator: Option<String>,
    /// `c:numFmt` with `sourceLinked="0"`.
    pub(super) fmt: Option<String>,
    pub(super) pos: Option<LabelPos>,
}

impl LabelParts {
    /// These settings over `base`: each one said here wins, the rest come from `base`.
    pub(super) fn over(&self, base: &LabelParts) -> LabelParts {
        LabelParts {
            ser_name: self.ser_name.or(base.ser_name),
            cat_name: self.cat_name.or(base.cat_name),
            val: self.val.or(base.val),
            percent: self.percent.or(base.percent),
            separator: self.separator.clone().or_else(|| base.separator.clone()),
            fmt: self.fmt.clone().or_else(|| base.fmt.clone()),
            pos: self.pos.or(base.pos),
        }
    }

    /// Whether a label made from these settings shows anything.
    pub(super) fn shows(&self) -> bool {
        [self.ser_name, self.cat_name, self.val, self.percent].contains(&Some(true))
    }
}

/// `c:dLblPos` (ECMA-376 Part 1 §21.2.2.48).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LabelPos {
    BestFit,
    Center,
    InsideEnd,
    InsideBase,
    OutsideEnd,
    /// `l`, `r`, `t`, `b`: not allowed on bars or pies.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Bar,
    Line,
    Area,
    Pie,
    Doughnut,
    Scatter,
    Radar,
    Stock,
    /// Surface and contour charts (`c:surfaceChart`, `c:surface3DChart`), drawn by [`super::surface`].
    Surface,
    Bubble,
}

impl Kind {
    /// The kind of a plot-area chart type element (`c:barChart`, `c:bubbleChart`…); `None` for
    /// types WordCraft doesn't draw.
    pub(super) fn of(name: &str) -> Option<Kind> {
        Some(match name {
            "c:barChart" | "c:bar3DChart" => Kind::Bar,
            "c:lineChart" | "c:line3DChart" => Kind::Line,
            "c:areaChart" | "c:area3DChart" => Kind::Area,
            "c:pieChart" | "c:pie3DChart" | "c:ofPieChart" => Kind::Pie,
            "c:doughnutChart" => Kind::Doughnut,
            "c:scatterChart" => Kind::Scatter,
            "c:radarChart" => Kind::Radar,
            "c:stockChart" => Kind::Stock,
            "c:surfaceChart" | "c:surface3DChart" => Kind::Surface,
            "c:bubbleChart" => Kind::Bubble,
            _ => return None,
        })
    }

    /// Whether points sit at their own x values (`c:xVal`) on a horizontal value axis, not in
    /// categories: scatter and bubble charts.
    pub(super) fn xy(self) -> bool {
        matches!(self, Kind::Scatter | Kind::Bubble)
    }

    /// Drawing order in a plot area of several chart types: areas at the back, then bars, then
    /// lines (stock included), scatters in front.
    pub(super) fn layer(self) -> u8 {
        match self {
            Kind::Area => 0,
            Kind::Bar => 1,
            Kind::Line | Kind::Stock => 2,
            Kind::Scatter | Kind::Bubble => 3,
            Kind::Pie | Kind::Doughnut | Kind::Radar | Kind::Surface => 4,
        }
    }
}

/// A bubble chart's sizing (`c:bubbleChart`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BubbleOpts {
    /// `c:bubbleScale`, percent of the default size, 0..=300.
    pub(super) scale: f64,
    /// `c:sizeRepresents val="w"`: sizes set the bubbles' widths, not their areas.
    pub(super) by_width: bool,
    /// `c:showNegBubbles`: negative sizes are drawn, at their magnitude.
    pub(super) negative: bool,
}

/// One chart type element of the plot area (`c:barChart`, `c:lineChart`…) and its series.
pub(super) struct Group {
    pub(super) kind: Kind,
    pub(super) grouping: Grouping,
    /// Gap between groups as a fraction of a bar's width.
    pub(super) gap: f32,
    /// Overlap of clustered bars, -1..1 (1 = all on top of each other).
    pub(super) overlap: f32,
    pub(super) series: Vec<Series>,
    /// Plotted on the secondary value axis.
    pub(super) secondary: bool,
    /// Position of the group's first series among all the chart's series.
    pub(super) first: usize,
    /// Hi-low lines and up/down bars (stock and line charts).
    pub(super) stock: Stock,
    /// Drawn with depth (`c:bar3DChart`, `c:line3DChart`, `c:area3DChart`).
    pub(super) depth: Option<Depth>,
    /// Colour and width of the series lines (`c:serLines`) of a stacked bar chart type, when drawn.
    pub(super) ser_lines: Option<(Rgb, f32)>,
    /// How empty cells are shown (`c:dispBlanksAs`), as this chart type supports it.
    pub(super) blanks: Blanks,
}

/// How a line or scatter series shows an empty cell (`c:dispBlanksAs`, ECMA-376 Part 1 §21.2.2.42).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Blanks {
    /// The line breaks at the empty point.
    Gap,
    /// The line joins the points either side of the empty one.
    Span,
    /// The empty point is drawn at 0.
    Zero,
}

impl Blanks {
    /// The method `kind` with `grouping` uses when the chart asks for `asked` (`None`: no
    /// `c:dispBlanksAs`; `Some(None)`: the element without a value, which the schema reads as zero).
    /// A method the chart type does not support falls back to that type's default.
    pub(super) fn resolve(asked: Option<Option<&str>>, kind: Kind, grouping: Grouping) -> Blanks {
        let stacked = grouping != Grouping::Clustered;
        let default = if stacked && matches!(kind, Kind::Line | Kind::Area) { Blanks::Zero } else { Blanks::Gap };
        let want = match asked {
            None => return default,
            Some(None | Some("zero")) => Blanks::Zero,
            Some(Some("gap")) => Blanks::Gap,
            Some(Some("span")) => Blanks::Span,
            Some(Some(_)) => return default,
        };
        let supported = match (kind, want) {
            (_, Blanks::Zero) => true,
            (Kind::Line | Kind::Area, _) if stacked => false,
            (Kind::Line | Kind::Scatter | Kind::Radar | Kind::Stock, _) => true,
            (Kind::Bar | Kind::Pie | Kind::Doughnut | Kind::Area, Blanks::Gap) => true,
            _ => false,
        };
        if supported { want } else { default }
    }

    /// Whether empty points of a series of `kind` are drawn at 0 (line and scatter series only).
    pub(super) fn zero_fills(self, kind: Kind) -> bool {
        self == Blanks::Zero && matches!(kind, Kind::Line | Kind::Scatter)
    }
}

/// How a 3-D bar, line or area chart type lays its series out along the depth axis.
#[derive(Clone, Copy, Debug)]
pub(super) struct Depth {
    /// Each series in its own row, one behind another (`c:grouping` = `standard`; 3-D lines
    /// always).
    pub(super) rows: bool,
    /// Gap between rows as a fraction of a row's depth (`c:gapDepth`).
    pub(super) gap_depth: f32,
}

impl Group {
    pub(super) fn stacked(&self) -> bool {
        self.grouping != Grouping::Clustered
    }
}

/// Hi-low lines (`c:hiLowLines`) and up/down bars (`c:upDownBars`) of a stock or line chart.
#[derive(Default)]
pub(super) struct Stock {
    /// Colour and width of the hi-low lines, when drawn.
    pub(super) hi_low: Option<(Rgb, f32)>,
    pub(super) up_down: Option<UpDown>,
    /// Colour and width of the drop lines (`c:dropLines`), when drawn.
    pub(super) drop: Option<(Rgb, f32)>,
}

/// Up/down bars: their gap (fraction of a bar's width) and the style of rising and falling ones.
pub(super) struct UpDown {
    pub(super) gap: f32,
    pub(super) up: BarStyle,
    pub(super) down: BarStyle,
}

pub(super) struct BarStyle {
    pub(super) fill: Option<Rgb>,
    pub(super) outline: Option<(Rgb, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grouping {
    Clustered,
    Stacked,
    Percent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pos {
    Right,
    Left,
    Top,
    Bottom,
}

/// An axis title as the file gives it: its text and the look of its first run.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct AxisTitle {
    pub(super) text: String,
    /// Points.
    pub(super) size: f32,
    pub(super) color: Rgb,
    pub(super) bold: bool,
}

/// One value axis (or category axis) as the file states it.
#[derive(Default)]
pub(super) struct Axis {
    pub(super) deleted: bool,
    /// Major gridlines (`c:majorGridlines`), drawn even when the axis is deleted.
    pub(super) grid: bool,
    /// Colour and width of the major gridlines.
    pub(super) grid_style: (Rgb, f32),
    /// Minor gridlines (`c:minorGridlines`).
    pub(super) minor_grid: bool,
    pub(super) minor_style: (Rgb, f32),
    /// The axis title (`c:title`), drawn even when the axis is deleted.
    pub(super) title: Option<AxisTitle>,
    pub(super) line: bool,
    /// `c:crossBetween val="midCat"`: categories sit on the tick marks, not between them.
    pub(super) mid: bool,
    pub(super) min: Option<f64>,
    pub(super) max: Option<f64>,
    /// `c:majorUnit`: the step between ticks, when the file sets one (finite and > 0).
    pub(super) major: Option<f64>,
    /// Number format of the tick labels, when not linked to the source data.
    pub(super) fmt: Option<String>,
    /// `c:scaling/c:orientation val="maxMin"`: the axis runs the other way (categories or values
    /// in reverse order).
    pub(super) reversed: bool,
    /// `c:tickLblSkip`: a label on every n-th category, counted from the first (`None`: Word picks).
    pub(super) label_interval: Option<u32>,
    /// `c:tickMarkSkip`: a tick mark (and category gridline) at every n-th category boundary.
    pub(super) mark_interval: Option<u32>,
    /// `c:scaling/c:logBase` (§21.2.2.95): a logarithmic value axis of this base (2..1000).
    pub(super) log_base: Option<f64>,
    /// `c:dispUnits` (§21.2.2.46): tick labels show the value divided by this unit.
    pub(super) disp_unit: Option<f64>,
    /// The display units label (`c:dispUnitsLbl`) drawn beside the axis, when the file has one.
    pub(super) disp_label: Option<String>,
    /// The tick-label size from the axis' own `c:txPr`, points, when the file sets one.
    pub(super) label_size: Option<f32>,
    /// Where this axis crosses the other one (`c:crosses` / `c:crossesAt`), when the file says.
    pub(super) crosses: Option<Crosses>,
    /// Where its tick labels sit (`c:tickLblPos`).
    pub(super) tick_pos: TickPos,
    /// The axis line's colour and width (`c:spPr/a:ln`), when the file states a colour.
    pub(super) line_style: Option<(Rgb, f32)>,
    /// Its tick labels' text properties (`c:txPr`).
    pub(super) text: TextProps,
    /// `c:majorTickMark` (§21.2.2.101): marks at the major ticks.
    pub(super) major_tick: TickMark,
    /// `c:minorTickMark` (§21.2.2.111): marks at the minor ticks.
    pub(super) minor_tick: TickMark,
}

/// Where an axis crosses the other axis (ECMA-376 Part 1 §21.2.2.33, §21.2.2.34).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Crosses {
    /// At zero, or at the end of the range nearer zero when zero is outside it.
    AutoZero,
    Min,
    Max,
    At(f64),
}

/// Where an axis's tick labels sit (`c:tickLblPos`, §21.2.2.207).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum TickPos {
    /// Beside the axis line, wherever it crosses.
    #[default]
    NextTo,
    /// At the low end of the other axis (under a column chart's plot).
    Low,
    /// At the high end of the other axis; drawn as [`TickPos::NextTo`] for now.
    High,
    None,
}

/// Text properties a chart element states for itself (its rich text's first run, its default
/// run properties or its `c:txPr`); what it leaves out comes from the chart's own `c:txPr`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct TextProps {
    /// Points.
    pub(super) size: Option<f32>,
    pub(super) bold: Option<bool>,
    pub(super) color: Option<Rgb>,
}

impl TextProps {
    /// These properties, with `base` filling in what they leave out.
    pub(super) fn or(self, base: TextProps) -> TextProps {
        TextProps { size: self.size.or(base.size), bold: self.bold.or(base.bold), color: self.color.or(base.color) }
    }
}

/// A chart's data table (`c:dTable`, §21.2.2.54): the plotted values in a grid under the plot.
#[derive(Clone, Copy, Debug)]
pub(super) struct DataTable {
    /// `c:showHorzBorder`, `c:showVertBorder`, `c:showOutline`, `c:showKeys`.
    pub(super) horz: bool,
    pub(super) vert: bool,
    pub(super) outline: bool,
    pub(super) keys: bool,
    pub(super) text: TextProps,
    /// Colour and width of its borders.
    pub(super) line: (Rgb, f32),
}

/// Where an axis' tick marks sit against its line (ST_TickMark, §21.2.3.48).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum TickMark {
    #[default]
    None,
    /// Outside the plot area, towards the labels.
    Out,
    /// Inside the plot area.
    In,
    /// Across the axis line.
    Cross,
}

impl TickMark {
    /// A tick mark element: `cross` when it has no `val` (the schema default), no marks for an
    /// unknown value.
    pub(super) fn of(val: Option<&str>) -> TickMark {
        match val.map(str::trim) {
            None | Some("cross") => TickMark::Cross,
            Some("out") => TickMark::Out,
            Some("in") => TickMark::In,
            Some(_) => TickMark::None,
        }
    }
}

/// One point's own colours, from its `c:dPt`: the fill (bars, slices, bubbles), the line into
/// it (line, scatter and radar: `c:spPr/a:ln`) and its marker (`c:marker/c:spPr`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct PointFmt {
    pub(super) fill: Option<Rgb>,
    pub(super) line: Option<Rgb>,
    pub(super) marker: Option<Rgb>,
}

impl PointFmt {
    /// Whether the point has a colour of its own (fill, line or marker).
    pub(super) fn coloured(&self) -> bool {
        self.fill.is_some() || self.line.is_some() || self.marker.is_some()
    }
}

pub(super) struct Series {
    pub(super) name: String,
    /// The series' `c:idx` (an `xsd:unsignedInt`), which picks its automatic colour; `None`
    /// when missing or not a valid number.
    pub(super) idx: Option<usize>,
    /// `c:order`: the place in the legend.
    pub(super) order: Option<i64>,
    pub(super) color: Option<Rgb>,
    pub(super) line_w: f32,
    /// Whether the series is drawn as a line (scatter series without one get markers).
    pub(super) line: bool,
    pub(super) values: Vec<Option<f64>>,
    /// Scatter x values (index + 1 when the file has none).
    pub(super) xs: Vec<Option<f64>>,
    /// Bubble sizes (`c:bubbleSize`); empty for other chart types, or when the file has none.
    pub(super) sizes: Vec<Option<f64>>,
    /// Per-point colours from `c:dPt`.
    pub(super) points: Vec<PointFmt>,
    /// Outline colour of each point (bubbles): its `c:dPt`'s `a:ln` when it has one, else the
    /// series'; `None` for no line (`a:noFill`, or no colour).
    pub(super) outlines: Vec<Option<Rgb>>,
    pub(super) fmt: Option<String>,
    /// Format code of the scatter x values' cache.
    pub(super) x_fmt: Option<String>,
    /// Data labels on or off for this series (`c:dLbls` of its own), when it says; once the
    /// chart is read, whether any of its points shows a label.
    pub(super) labels: Option<bool>,
    /// What the series' data labels show (its own `c:dLbls`, then the chart type's).
    pub(super) label_parts: LabelParts,
    /// Per-point `c:dLbl` settings, indexed by point; empty when the series has none.
    pub(super) point_labels: Vec<Option<LabelParts>>,
    /// Category names for labels that show them (empty unless one does).
    pub(super) label_cats: Vec<String>,
    /// Sum of the series' drawn values (missing and negative ones count as 0), for percentages.
    pub(super) label_total: f64,
    /// The values as the file has them, for data labels (`values` become shares in a 100%
    /// stacked chart); empty when the series shows no labels.
    pub(super) raw: Vec<Option<f64>>,
    /// Trendlines (`c:trendline`) drawn over the series.
    pub(super) trendlines: Vec<Trendline>,
    /// Whether negative bars are drawn inverted (`c:invertIfNegative` on a solid or automatic fill).
    pub(super) invert: bool,
    /// Word 2010's fill of inverted bars (`c14:invertSolidFillFmt`); white without it.
    pub(super) invert_fill: Option<Rgb>,
    /// Per-point `c:dPt/c:invertIfNegative`, overriding the series' flag for that point.
    pub(super) point_invert: Vec<Option<bool>>,
    /// `c:smooth`: the line is drawn as a curve through the points.
    pub(super) smooth: bool,
    /// Pie slice explosion (`c:explosion`) of each point, percent of the radius: the point's
    /// `c:dPt` value, else the series'.
    pub(super) explosion: Vec<u32>,
    /// Error bars (`c:errBars`) drawn over the series.
    pub(super) err_bars: Vec<ErrBars>,
    /// A gradient fill (`a:gradFill`) its columns are painted with; `color` is its first colour.
    pub(super) shading: Option<Fill>,
}
