//! Safe, non-executable visualizations embedded in agent markdown.
//!
//! A visualization is JSON inside a `trek-viz` fenced block. The schema deliberately has no
//! escape hatch for HTML, CSS, URLs, file paths, scripts, or event handlers: renderers choose all
//! presentation from these semantic values.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

pub(crate) mod lenient;
mod salvage;

pub const VERSION: u8 = 1;
pub const MAX_PAYLOAD_BYTES: usize = 32 * 1024;
pub const MAX_TEXT_CHARS: usize = 256;
pub const MAX_MARKS: usize = 128;
pub const MAX_MOCK_DEPTH: usize = 8;
pub const MAX_ABS_VALUE: f64 = 1_000_000_000_000_000.0;
/// Short strings a renderer sets in tight places: stat values and deltas, units, ids, layer
/// items, timeline ticks.
pub const MAX_SHORT_CHARS: usize = 48;
/// Lines on one chart: past six, hues stop being told apart (fold the tail into "Other").
pub const MAX_SERIES: usize = 6;
pub const MAX_PARTS: usize = 12;
pub const MAX_TILES: usize = 24;
pub const MAX_TREND_POINTS: usize = 256;
pub const MAX_COLUMNS: usize = 20;
pub const MAX_ROWS: usize = 100;
pub const MAX_TABLE_CELLS: usize = 1000;
pub const MAX_EVENTS: usize = 64;
pub const MAX_FLOW_NODES: usize = 40;
pub const MAX_FLOW_EDGES: usize = 80;
pub const MAX_LAYERS: usize = 12;
pub const MAX_LAYER_ITEMS: usize = 16;
pub const MAX_TABS: usize = 12;
/// A year of days on one line.
pub const MAX_LINE_POINTS: usize = 366;
pub const MAX_HEAT_CELLS: usize = 400;
/// A month of days across.
pub const MAX_HEAT_COLUMNS: usize = 31;
pub const MAX_LANES: usize = 24;
pub const MAX_TICKS: usize = 400;

/// Every `type` the schema knows, in the order the instructions list them.
pub const TYPES: &[&str] = &[
    "bar", "line", "donut", "stats", "table", "heatmap", "treemap", "timeline", "flow", "layers",
    "mockup",
];

/// Instructions suitable for including verbatim in an agent capability prompt: native
/// visualizations, and that TeX math in an answer is typeset. Every session carries them, so they
/// stay terse (`instructions_stay_compact`).
pub const AGENT_INSTRUCTIONS: &str = "When a picture clarifies the answer, add a fenced `trek-viz` block of strict JSON, then its takeaway in prose. \
Make it look better than the plainest one that would do: say the finding in the title, pick the type whose shape shows it, order marks by size unless they have an order of their own, give units, and tone only the mark or two that are the point. \
Each has version:1, title, summary, type, and its fields (? optional; null = no value): \
bar bars[{label,value}], x_label?, y_label?, unit?; \
line x_labels, series[{label,values}] (≤6, a value per x label), area?:bool, x_label?, y_label?, unit?; \
donut parts[{label,value>0}], unit?; \
stats tiles[{label,value:string,delta?:string,trend?:[numbers]}]; \
table columns (\"\" for none), rows of [string|number] or {cells,tone}; \
heatmap x_labels, y_labels, values (a row per y label), unit?; \
treemap items[{label,weight>0}], unit?; \
timeline events[{label,start,end?,lane?}]: numbers with unit?, or strings from ticks[axis labels]; \
flow nodes[{id,label,detail?,group?}], edges[{from,to,label?}]; \
layers layers[{label,detail?,items?:[string]}], top first; \
mockup nodes, a tree of {kind,text?,value?,children?}: containers row, column, card, list, nav, tabs (text children; value = active), frame (device phone|browser|window|tablet); leaves with text: text, button, badge, metric (+value), input (value?), toggle (value on|off), avatar, image (value wide|square|tall), progress (value 0-100), divider. \
Any mark may set tone: neutral, accent, positive, warning, negative, info. No HTML, CSS, URLs, paths or scripts. Limits: 128 marks, text 256 chars (units, stat values 48). \
TeX math is typeset: `$…$` or `\\(…\\)` inline, `$$…$$` or `\\[…\\]` on a line of its own.";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Visualization {
    pub version: u8,
    pub title: String,
    pub summary: String,
    #[serde(flatten)]
    pub content: VisualizationContent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VisualizationContent {
    Bar {
        bars: Vec<BarMark>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x_label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y_label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    Heatmap {
        x_labels: Vec<String>,
        y_labels: Vec<String>,
        /// None: a cell with no value, drawn as a gap.
        values: Vec<Vec<Option<f64>>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    Treemap {
        items: Vec<TreemapItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    Mockup {
        nodes: Vec<MockNode>,
    },
    /// Values over an ordered x axis, one line per series.
    Line {
        x_labels: Vec<String>,
        series: Vec<LineSeries>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        area: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x_label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y_label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    /// Part-to-whole at a glance.
    Donut {
        parts: Vec<DonutPart>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    /// Headline figures: when the number is the chart.
    Stats {
        tiles: Vec<StatTile>,
    },
    Table {
        columns: Vec<String>,
        rows: Vec<TableRow>,
    },
    /// Plans, phases, a gantt: spans and milestones along one axis.
    Timeline {
        events: Vec<TimelineEvent>,
        /// Ordinal axis labels; string positions name one of them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ticks: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    /// A node-and-edge diagram, laid out by the renderer.
    Flow {
        nodes: Vec<FlowNode>,
        #[serde(default)]
        edges: Vec<FlowEdge>,
    },
    /// An exploded stack of planes, top first: architecture tiers, z-order, design layers.
    Layers {
        layers: Vec<Layer>,
    },
    /// What nothing could be read from, as it was written. Only [`read`] makes one: it isn't a
    /// `type` a block can ask for.
    #[serde(rename = "text")]
    Plain {
        text: String,
    },
}

impl VisualizationContent {
    /// The wire name of this variant's `type`.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Bar { .. } => "bar",
            Self::Heatmap { .. } => "heatmap",
            Self::Treemap { .. } => "treemap",
            Self::Mockup { .. } => "mockup",
            Self::Line { .. } => "line",
            Self::Donut { .. } => "donut",
            Self::Stats { .. } => "stats",
            Self::Table { .. } => "table",
            Self::Timeline { .. } => "timeline",
            Self::Flow { .. } => "flow",
            Self::Layers { .. } => "layers",
            Self::Plain { .. } => "text",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarMark {
    pub label: String,
    pub value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<SemanticTone>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreemapItem {
    pub label: String,
    pub weight: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<SemanticTone>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineSeries {
    pub label: String,
    /// None: a point with no value, drawn as a gap.
    pub values: Vec<Option<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<SemanticTone>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DonutPart {
    pub label: String,
    pub value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<SemanticTone>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatTile {
    pub label: String,
    /// Already formatted by the agent ("1,284", "99.94%", "$4.2M").
    pub value: String,
    /// Signed change against a named period ("+12% vs last week").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta: Option<String>,
    /// A sparkline of recent values, oldest first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trend: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<SemanticTone>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TableCell {
    Number(f64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TonedRow {
    pub cells: Vec<TableCell>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<SemanticTone>,
}

/// A table row: its cells, or its cells with a tone that tints the whole row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TableRow {
    Cells(Vec<TableCell>),
    Toned(TonedRow),
}

impl TableRow {
    pub fn cells(&self) -> &[TableCell] {
        match self {
            Self::Cells(cells) => cells,
            Self::Toned(row) => &row.cells,
        }
    }

    pub fn tone(&self) -> Option<SemanticTone> {
        match self {
            Self::Cells(_) => None,
            Self::Toned(row) => row.tone,
        }
    }
}

/// A position on a timeline: a number on a numeric axis, or one of the `ticks`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TimePoint {
    Number(f64),
    Tick(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimelineEvent {
    pub label: String,
    pub start: TimePoint,
    /// None: a milestone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<TimePoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<SemanticTone>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowNode {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<SemanticTone>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowEdge {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<SemanticTone>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MockNode {
    pub kind: MockNodeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<SemanticTone>,
    /// Only on a `frame`: the chrome drawn around it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<MockDevice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<MockNode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SemanticTone {
    Neutral,
    Accent,
    Positive,
    Warning,
    Negative,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MockNodeKind {
    Row,
    Column,
    Card,
    Text,
    Metric,
    Button,
    Badge,
    Divider,
    Input,
    Toggle,
    Progress,
    Avatar,
    Image,
    List,
    Tabs,
    Nav,
    Frame,
}

impl MockNodeKind {
    /// Kinds that hold children.
    pub fn is_container(self) -> bool {
        matches!(
            self,
            Self::Row
                | Self::Column
                | Self::Card
                | Self::List
                | Self::Tabs
                | Self::Nav
                | Self::Frame
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MockDevice {
    Phone,
    Browser,
    Window,
    Tablet,
}

/// A progress node's `value` ("64", "64%") as a fraction, when it is one.
pub fn progress_fraction(value: &str) -> Option<f64> {
    let n: f64 = value.trim().trim_end_matches('%').trim().parse().ok()?;
    (n.is_finite() && (0.0..=100.0).contains(&n)).then_some(n / 100.0)
}

/// Placeholder shapes an `image` node may take.
pub const IMAGE_SHAPES: &[&str] = &["wide", "square", "tall"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisualizationError {
    PayloadTooLarge { bytes: usize, max: usize },
    InvalidJson(String),
    UnsupportedVersion(u8),
    Invalid(String),
}

impl fmt::Display for VisualizationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PayloadTooLarge { bytes, max } => write!(
                f,
                "visualization payload is {bytes} bytes; maximum is {max}"
            ),
            Self::InvalidJson(error) => write!(f, "invalid visualization JSON: {error}"),
            Self::UnsupportedVersion(version) => write!(
                f,
                "unsupported visualization schema version {version}; expected {VERSION}"
            ),
            Self::Invalid(error) => write!(f, "invalid visualization: {error}"),
        }
    }
}

impl std::error::Error for VisualizationError {}

/// What can be read from a `trek-viz` block still being written.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Partial {
    /// `type` and `title`, once each has been written in full.
    pub kind: Option<String>,
    pub title: Option<String>,
    /// The visualization as far as it's written, in whole marks: the text cut back to the last
    /// complete element of an open array and closed, when that validates.
    pub drawable: Option<Visualization>,
    /// The top-level object has closed: only the fence is missing.
    pub complete: bool,
}

/// One open object or array while scanning partial JSON.
struct Open {
    array: bool,
    /// Just past its last complete member (just past the bracket while it has none).
    good: usize,
    /// An object is past a key's `:` and so reading a value.
    value: bool,
}

/// Read what can be drawn from `payload`, a `trek-viz` block's JSON as far as it's arrived.
///
/// One linear scan finds the type and title and where each open array last ended an element;
/// then the text is cut back to one of those and closed, innermost array first, until it
/// validates (a few tries at most, each one ordinary `parse`). Marks still being written are
/// left out rather than guessed at, so a value never shows as `12` on its way to `128`.
pub fn parse_partial(payload: &str) -> Partial {
    let bytes = payload.as_bytes();
    let mut partial = Partial::default();
    let mut stack: Vec<Open> = Vec::new();
    let (mut in_string, mut escaped, mut string_start) = (false, false, 0);
    // The top-level key whose value is being read.
    let mut key: Option<(usize, usize)> = None;
    let mut end = None;
    for (i, &b) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
                let Some(open) = stack.last_mut() else { break };
                let is_value = open.array || open.value;
                if is_value {
                    open.good = i + 1;
                }
                if stack.len() == 1 {
                    if !is_value {
                        key = Some((string_start, i + 1));
                    } else if let Some((ks, ke)) = key.take() {
                        let text =
                            || serde_json::from_str::<String>(&payload[string_start..=i]).ok();
                        match &payload[ks..ke] {
                            "\"type\"" => partial.kind = text(),
                            "\"title\"" => partial.title = text(),
                            _ => {}
                        }
                    }
                }
            }
            continue;
        }
        match b {
            b'"' if !stack.is_empty() => {
                in_string = true;
                string_start = i;
            }
            b'{' | b'[' => {
                if stack.len() == 1 {
                    key = None;
                }
                stack.push(Open {
                    array: b == b'[',
                    good: i + 1,
                    value: false,
                });
            }
            b'}' | b']' if !stack.is_empty() => {
                stack.pop();
                match stack.last_mut() {
                    Some(parent) => parent.good = i + 1,
                    None => {
                        end = Some(i + 1);
                        break;
                    }
                }
            }
            b':' => {
                if let Some(open) = stack.last_mut() {
                    open.value = true;
                }
            }
            b',' => {
                if let Some(open) = stack.last_mut() {
                    open.good = i;
                    open.value = false;
                }
                if stack.len() == 1 {
                    key = None;
                }
            }
            _ if stack.is_empty() && !b.is_ascii_whitespace() => break,
            _ => {}
        }
    }
    if payload.len() > MAX_PAYLOAD_BYTES {
        return partial;
    }
    if let Some(end) = end {
        partial.complete = true;
        partial.drawable = parse(&payload[..end]).ok();
        return partial;
    }
    // Where to cut: each open array, innermost first, then the top-level object itself.
    let cuts = (0..stack.len())
        .rev()
        .filter(|&k| k == 0 || stack[k].array)
        .take(4);
    for k in cuts {
        let mut text = payload[..stack[k].good].to_string();
        for open in stack[..=k].iter().rev() {
            text.push(if open.array { ']' } else { '}' });
        }
        if let Ok(visualization) = parse(&text) {
            partial.drawable = Some(visualization);
            break;
        }
    }
    partial
}

/// What a finished block draws.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub visualization: Visualization,
    /// What was left out or drawn another way, each in a few words: one quiet line under the
    /// picture. Empty when the block was drawn as it was written.
    pub notes: Vec<trek_i18n::Said>,
    /// Text cut to fit, with the whole of it.
    pub whole: Vec<(String, String)>,
}

impl Drawn {
    /// A drawing with nothing to say about it: one read as it was written.
    pub fn plainly(visualization: &Visualization) -> Drawn {
        Drawn {
            visualization: visualization.clone(),
            notes: Vec::new(),
            whole: Vec::new(),
        }
    }

    /// The whole of `text`, when it was cut to fit.
    pub fn whole(&self, text: &str) -> Option<&str> {
        self.whole
            .iter()
            .find(|(cut, _)| cut == text)
            .map(|(_, whole)| whole.as_str())
    }
}

/// Read a finished block's `payload` as a picture. There is always one: a block the strict
/// reader refuses is repaired, drawn in part, drawn as another type, listed or, at the last,
/// shown as its own text. What that left out is in `notes`.
pub fn read(payload: &str) -> Drawn {
    let reading = lenient::read(payload, salvage::is_known_key);
    if !reading.repeats
        && let Ok(visualization) = strict(payload)
    {
        return Drawn {
            visualization,
            notes: Vec::new(),
            whole: Vec::new(),
        };
    }
    let salvaged = salvage::salvage(payload, reading);
    Drawn {
        visualization: salvaged.visualization,
        notes: salvaged.notes,
        whole: salvaged.whole,
    }
}

/// Parse a visualization JSON payload (without its markdown fence) that can be drawn as it was
/// meant: one the strict reader takes, or one whose slips have only one reading, with nothing
/// left out. Anything else is an error here, though [`read`] still draws it.
pub fn parse(payload: &str) -> Result<Visualization, VisualizationError> {
    if payload.len() > MAX_PAYLOAD_BYTES {
        return Err(VisualizationError::PayloadTooLarge {
            bytes: payload.len(),
            max: MAX_PAYLOAD_BYTES,
        });
    }
    let reading = lenient::read(payload, salvage::is_known_key);
    let error = match strict(payload) {
        Ok(visualization) if !reading.repeats => return Ok(visualization),
        Ok(_) => VisualizationError::InvalidJson("a key is repeated".into()),
        Err(error) => error,
    };
    let salvaged = salvage::salvage(payload, reading);
    if salvaged.as_asked {
        Ok(salvaged.visualization)
    } else {
        Err(error)
    }
}

/// Exactly the schema, exactly as documented.
fn strict(payload: &str) -> Result<Visualization, VisualizationError> {
    if payload.len() > MAX_PAYLOAD_BYTES {
        return Err(VisualizationError::PayloadTooLarge {
            bytes: payload.len(),
            max: MAX_PAYLOAD_BYTES,
        });
    }
    let value: Value = serde_json::from_str(payload)
        .map_err(|error| VisualizationError::InvalidJson(error.to_string()))?;
    reject_unknown_top_level_fields(&value)?;
    let visualization: Visualization = serde_json::from_value(value)
        .map_err(|error| VisualizationError::InvalidJson(error.to_string()))?;
    validate(&visualization)?;
    Ok(visualization)
}

/// Validate a programmatically constructed visualization.
pub fn validate(visualization: &Visualization) -> Result<(), VisualizationError> {
    if visualization.version != VERSION {
        return Err(VisualizationError::UnsupportedVersion(
            visualization.version,
        ));
    }
    text("title", &visualization.title, true)?;
    text("summary", &visualization.summary, true)?;

    match &visualization.content {
        VisualizationContent::Bar {
            bars,
            x_label,
            y_label,
            unit,
        } => {
            dataset("bar", bars.len())?;
            optional_text("x_label", x_label)?;
            optional_text("y_label", y_label)?;
            short_opt("unit", unit)?;
            for (index, bar) in bars.iter().enumerate() {
                text(&format!("bars[{index}].label"), &bar.label, false)?;
                number(&format!("bars[{index}].value"), bar.value)?;
            }
        }
        VisualizationContent::Heatmap {
            x_labels,
            y_labels,
            values,
            unit,
        } => {
            if x_labels.is_empty() || y_labels.is_empty() {
                return invalid("heatmap axes must be nonempty");
            }
            if x_labels.len() > MAX_HEAT_COLUMNS
                || x_labels.len().saturating_mul(y_labels.len()) > MAX_HEAT_CELLS
            {
                return invalid(format!(
                    "heatmap has more than {MAX_HEAT_CELLS} cells or {MAX_HEAT_COLUMNS} columns"
                ));
            }
            short_opt("unit", unit)?;
            if values.len() != y_labels.len()
                || values.iter().any(|row| row.len() != x_labels.len())
            {
                return invalid(
                    "heatmap values must have one row per y label and one value per x label",
                );
            }
            for (axis, labels) in [("x_labels", x_labels), ("y_labels", y_labels)] {
                for (index, label) in labels.iter().enumerate() {
                    text(&format!("{axis}[{index}]"), label, false)?;
                }
            }
            for (row, values) in values.iter().enumerate() {
                for (column, value) in values.iter().enumerate() {
                    point(&format!("values[{row}][{column}]"), *value)?;
                }
            }
        }
        VisualizationContent::Treemap { items, unit } => {
            dataset("treemap", items.len())?;
            short_opt("unit", unit)?;
            for (index, item) in items.iter().enumerate() {
                text(&format!("items[{index}].label"), &item.label, false)?;
                number(&format!("items[{index}].weight"), item.weight)?;
                if item.weight <= 0.0 {
                    return invalid(format!("items[{index}].weight must be positive"));
                }
            }
        }
        VisualizationContent::Mockup { nodes } => {
            if nodes.is_empty() {
                return invalid("mockup nodes must be nonempty");
            }
            let mut count = 0;
            for (index, node) in nodes.iter().enumerate() {
                validate_node(node, 1, false, &mut count, &format!("nodes[{index}]"))?;
            }
        }
        VisualizationContent::Line {
            x_labels,
            series,
            x_label,
            y_label,
            unit,
            ..
        } => {
            if x_labels.len() < 2 {
                return invalid("line needs at least two x labels");
            }
            if x_labels.len() > MAX_LINE_POINTS {
                return invalid(format!("line has more than {MAX_LINE_POINTS} points"));
            }
            labels("x_labels", x_labels, false)?;
            optional_text("x_label", x_label)?;
            optional_text("y_label", y_label)?;
            short_opt("unit", unit)?;
            if series.is_empty() || series.len() > MAX_SERIES {
                return invalid(format!("line needs 1 to {MAX_SERIES} series"));
            }
            for (index, line) in series.iter().enumerate() {
                text(&format!("series[{index}].label"), &line.label, false)?;
                if line.values.len() != x_labels.len() {
                    return invalid(format!("series[{index}] must have one value per x label"));
                }
                for (at, value) in line.values.iter().enumerate() {
                    point(&format!("series[{index}].values[{at}]"), *value)?;
                }
            }
        }
        VisualizationContent::Donut { parts, unit } => {
            if parts.is_empty() || parts.len() > MAX_PARTS {
                return invalid(format!("donut needs 1 to {MAX_PARTS} parts"));
            }
            short_opt("unit", unit)?;
            for (index, part) in parts.iter().enumerate() {
                text(&format!("parts[{index}].label"), &part.label, false)?;
                number(&format!("parts[{index}].value"), part.value)?;
                if part.value < 0.0 {
                    return invalid(format!("parts[{index}].value must not be negative"));
                }
            }
            if parts.iter().all(|part| part.value == 0.0) {
                return invalid("donut needs a part above 0");
            }
        }
        VisualizationContent::Stats { tiles } => {
            if tiles.is_empty() || tiles.len() > MAX_TILES {
                return invalid(format!("stats needs 1 to {MAX_TILES} tiles"));
            }
            for (index, tile) in tiles.iter().enumerate() {
                text(&format!("tiles[{index}].label"), &tile.label, false)?;
                short(&format!("tiles[{index}].value"), &tile.value)?;
                short_opt(&format!("tiles[{index}].delta"), &tile.delta)?;
                if let Some(trend) = &tile.trend {
                    if trend.len() < 2 || trend.len() > MAX_TREND_POINTS {
                        return invalid(format!(
                            "tiles[{index}].trend needs 2 to {MAX_TREND_POINTS} values"
                        ));
                    }
                    for (point, value) in trend.iter().enumerate() {
                        number(&format!("tiles[{index}].trend[{point}]"), *value)?;
                    }
                }
            }
        }
        VisualizationContent::Table { columns, rows } => {
            if columns.is_empty() || columns.len() > MAX_COLUMNS {
                return invalid(format!("table needs 1 to {MAX_COLUMNS} columns"));
            }
            labels("columns", columns, false)?;
            if rows.is_empty() || rows.len() > MAX_ROWS {
                return invalid(format!("table needs 1 to {MAX_ROWS} rows"));
            }
            if rows.len() * columns.len() > MAX_TABLE_CELLS {
                return invalid(format!("table has more than {MAX_TABLE_CELLS} cells"));
            }
            for (index, row) in rows.iter().enumerate() {
                if row.cells().len() != columns.len() {
                    return invalid(format!("rows[{index}] must have one cell per column"));
                }
                for (column, cell) in row.cells().iter().enumerate() {
                    let field = format!("rows[{index}][{column}]");
                    match cell {
                        TableCell::Number(value) => number(&field, *value)?,
                        TableCell::Text(value) => text(&field, value, false)?,
                    }
                }
            }
        }
        VisualizationContent::Timeline {
            events,
            ticks,
            unit,
        } => {
            if events.is_empty() || events.len() > MAX_EVENTS {
                return invalid(format!("timeline needs 1 to {MAX_EVENTS} events"));
            }
            short_opt("unit", unit)?;
            if let Some(ticks) = ticks {
                if ticks.is_empty() || ticks.len() > MAX_TICKS {
                    return invalid(format!("timeline ticks need 1 to {MAX_TICKS} labels"));
                }
                labels("ticks", ticks, true)?;
                if let Some(dup) = ticks
                    .iter()
                    .enumerate()
                    .find(|(i, t)| ticks[..*i].contains(t))
                {
                    return invalid(format!("ticks[{}] repeats `{}`", dup.0, dup.1));
                }
            }
            let mut lanes = Vec::new();
            for (index, event) in events.iter().enumerate() {
                text(&format!("events[{index}].label"), &event.label, false)?;
                if let Some(lane) = &event.lane {
                    short(&format!("events[{index}].lane"), lane)?;
                    if !lanes.contains(lane) {
                        lanes.push(lane.clone());
                    }
                }
                let start = time_point(
                    &format!("events[{index}].start"),
                    &event.start,
                    ticks.as_deref(),
                )?;
                if let Some(end) = &event.end {
                    let end = time_point(&format!("events[{index}].end"), end, ticks.as_deref())?;
                    if end < start {
                        return invalid(format!("events[{index}] ends before it starts"));
                    }
                }
            }
            if lanes.len() > MAX_LANES {
                return invalid(format!("timeline has more than {MAX_LANES} lanes"));
            }
        }
        VisualizationContent::Flow { nodes, edges } => {
            if nodes.is_empty() || nodes.len() > MAX_FLOW_NODES {
                return invalid(format!("flow needs 1 to {MAX_FLOW_NODES} nodes"));
            }
            if edges.len() > MAX_FLOW_EDGES {
                return invalid(format!("flow has more than {MAX_FLOW_EDGES} edges"));
            }
            for (index, node) in nodes.iter().enumerate() {
                let path = format!("nodes[{index}]");
                identifier(&format!("{path}.id"), &node.id)?;
                if nodes[..index].iter().any(|other| other.id == node.id) {
                    return invalid(format!("{path}.id `{}` is not unique", node.id));
                }
                text(&format!("{path}.label"), &node.label, false)?;
                optional_text(&format!("{path}.detail"), &node.detail)?;
                if let Some(group) = &node.group {
                    short(&format!("{path}.group"), group)?;
                }
            }
            for (index, edge) in edges.iter().enumerate() {
                for (end, id) in [("from", &edge.from), ("to", &edge.to)] {
                    if !nodes.iter().any(|node| &node.id == id) {
                        return invalid(format!("edges[{index}].{end} names no node `{id}`"));
                    }
                }
                if edge.from == edge.to {
                    return invalid(format!("edges[{index}] connects `{}` to itself", edge.from));
                }
                if edges[..index]
                    .iter()
                    .any(|other| other.from == edge.from && other.to == edge.to)
                {
                    return invalid(format!(
                        "edges[{index}] repeats `{}` -> `{}`",
                        edge.from, edge.to
                    ));
                }
                short_opt(&format!("edges[{index}].label"), &edge.label)?;
            }
        }
        VisualizationContent::Layers { layers } => {
            if layers.is_empty() || layers.len() > MAX_LAYERS {
                return invalid(format!("layers needs 1 to {MAX_LAYERS} layers"));
            }
            for (index, layer) in layers.iter().enumerate() {
                text(&format!("layers[{index}].label"), &layer.label, false)?;
                optional_text(&format!("layers[{index}].detail"), &layer.detail)?;
                if layer.items.len() > MAX_LAYER_ITEMS {
                    return invalid(format!(
                        "layers[{index}] has more than {MAX_LAYER_ITEMS} items"
                    ));
                }
                labels(&format!("layers[{index}].items"), &layer.items, true)?;
            }
        }
        VisualizationContent::Plain { .. } => return invalid("not a type of its own"),
    }
    Ok(())
}

// Names models give a type, to the one it has. A name that is already a type's own needs no row.
const TYPE_ALIASES: &[(&str, &str)] = &[
    ("table_chart", "table"),
    ("data_table", "table"),
    ("column", "bar"),
    ("area_chart", "line"),
    ("sparkline", "line"),
    ("bars", "bar"),
    ("bar_chart", "bar"),
    ("barchart", "bar"),
    ("bar_graph", "bar"),
    ("column_chart", "bar"),
    ("histogram", "bar"),
    ("line_chart", "line"),
    ("linechart", "line"),
    ("area", "line"),
    ("doughnut", "donut"),
    ("pie", "donut"),
    ("pie_chart", "donut"),
    ("pie_graph", "donut"),
    ("stat", "stats"),
    ("statistics", "stats"),
    ("metrics", "stats"),
    ("kpi", "stats"),
    ("kpis", "stats"),
    ("heat_map", "heatmap"),
    ("matrix", "heatmap"),
    ("tree_map", "treemap"),
    ("gantt", "timeline"),
    ("time_line", "timeline"),
    ("roadmap", "timeline"),
    ("schedule", "timeline"),
    ("flowchart", "flow"),
    ("flow_chart", "flow"),
    ("diagram", "flow"),
    ("graph", "flow"),
    ("layer", "layers"),
    ("stack", "layers"),
    ("tiers", "layers"),
    ("wireframe", "mockup"),
    ("wire_frame", "mockup"),
    ("mock", "mockup"),
];

// `tone` names a renderer maps onto the six semantic tones; CSS and hex stay errors.
const TONE_ALIASES: &[(&str, &str)] = &[
    ("neutral", "neutral"),
    ("gray", "neutral"),
    ("grey", "neutral"),
    ("muted", "neutral"),
    ("secondary", "neutral"),
    ("default", "neutral"),
    ("accent", "accent"),
    ("primary", "accent"),
    ("purple", "accent"),
    ("violet", "accent"),
    ("positive", "positive"),
    ("green", "positive"),
    ("success", "positive"),
    ("ok", "positive"),
    ("good", "positive"),
    ("warning", "warning"),
    ("warn", "warning"),
    ("yellow", "warning"),
    ("orange", "warning"),
    ("amber", "warning"),
    ("caution", "warning"),
    ("negative", "negative"),
    ("red", "negative"),
    ("danger", "negative"),
    ("error", "negative"),
    ("fail", "negative"),
    ("failure", "negative"),
    ("critical", "negative"),
    ("info", "info"),
    ("blue", "info"),
    ("information", "info"),
];

// The mockup kinds models reach for that aren't in the schema, to the nearest one that is.
const MOCK_KINDS: &[(&str, &str)] = &[
    ("hstack", "row"),
    ("col", "column"),
    ("vstack", "column"),
    ("stack", "column"),
    ("box", "column"),
    ("container", "column"),
    ("div", "column"),
    ("section", "column"),
    ("group", "column"),
    ("panel", "card"),
    ("sheet", "card"),
    ("modal", "card"),
    ("dialog", "card"),
    ("popup", "card"),
    ("screen", "card"),
    ("label", "text"),
    ("heading", "text"),
    ("h1", "text"),
    ("h2", "text"),
    ("h3", "text"),
    ("paragraph", "text"),
    ("p", "text"),
    ("span", "text"),
    ("caption", "text"),
    ("text_field", "input"),
    ("textfield", "input"),
    ("field", "input"),
    ("search", "input"),
    ("search_bar", "input"),
    ("textarea", "input"),
    ("checkbox", "toggle"),
    ("switch", "toggle"),
    ("radio", "toggle"),
    ("slider", "progress"),
    ("spinner", "progress"),
    ("loader", "progress"),
    ("img", "image"),
    ("picture", "image"),
    ("photo", "image"),
    ("placeholder", "image"),
    ("icon", "avatar"),
    ("tag", "badge"),
    ("chip", "badge"),
    ("pill", "badge"),
    ("link", "button"),
    ("cta", "button"),
    ("hr", "divider"),
    ("separator", "divider"),
    ("spacer", "divider"),
    ("line", "divider"),
    ("stat", "metric"),
    ("kpi", "metric"),
    ("counter", "metric"),
    ("header", "nav"),
    ("footer", "nav"),
    ("toolbar", "nav"),
    ("navbar", "nav"),
    ("nav_bar", "nav"),
    ("menu", "nav"),
    ("menubar", "nav"),
    ("menu_bar", "nav"),
    ("sidebar", "nav"),
    ("tabbar", "nav"),
    ("tab_bar", "nav"),
    ("tab", "tabs"),
    ("segmented", "tabs"),
    ("segmented_control", "tabs"),
    ("ul", "list"),
    ("ol", "list"),
    ("window", "frame"),
    ("app", "frame"),
];

const MOCK_DEVICES: &[(&str, &str)] = &[
    ("ios", "phone"),
    ("iphone", "phone"),
    ("mobile", "phone"),
    ("mac", "window"),
    ("desktop", "window"),
    ("app", "window"),
    ("web", "browser"),
    ("site", "browser"),
    ("page", "browser"),
    ("ipad", "tablet"),
];

// Every top-level and mark-level field or alias, for folding a wrong-case key to its spelling.
const KNOWN_KEYS: &[&str] = &[
    "version",
    "title",
    "summary",
    "type",
    "bars",
    "x_label",
    "y_label",
    "x_labels",
    "y_labels",
    "values",
    "items",
    "nodes",
    "series",
    "area",
    "unit",
    "parts",
    "tiles",
    "columns",
    "rows",
    "events",
    "ticks",
    "edges",
    "layers",
    "data",
    "slices",
    "segments",
    "metrics",
    "cards",
    "kpis",
    "headers",
    "links",
    "connections",
    "tiers",
    "phases",
    "milestones",
    "labels",
    "categories",
    "x_axis",
    "y_axis",
    "units",
    "description",
    "subtitle",
    "name",
    "heading",
    "label",
    "value",
    "weight",
    "tone",
    "color",
    "colour",
    "text",
    "kind",
    "children",
    "device",
    "start",
    "end",
    "lane",
    "id",
    "detail",
    "group",
    "cells",
    "delta",
    "trend",
    "from",
    "to",
    "x",
    "y",
    "points",
    "change",
    "sparkline",
    "size",
    "date",
    "time",
    "at",
    "begin",
    "until",
    "through",
    "track",
    "swimlane",
    "key",
    "body",
    "content",
    "contents",
    "components",
    "includes",
    "source",
    "target",
    "bar",
    "part",
    "tile",
    "column",
    "row",
    "item",
    "event",
    "tick",
    "node",
    "edge",
    "layer",
    "child",
    "milestone",
    "slice",
];

/// Vocabularies models use as timeline endpoints that already carry an order: ISO dates and
/// years (0), months (1), weekdays (2), quarters (3). Endpoints from different vocabularies
/// don't sort together.
fn time_rank(text: &str) -> Option<(u8, i64)> {
    const MONTHS: &[&str] = &[
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    const WEEKDAYS: &[&str] = &[
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    let text = text.trim();
    if text.len() >= 4
        && text.bytes().all(|b| b.is_ascii_digit() || b == b'-')
        && !text.contains("--")
    {
        let mut parts = text.split('-');
        let year = parts.next()?;
        let month: i64 = parts.next().map_or(Ok(0), str::parse).ok()?;
        let day: i64 = parts.next().map_or(Ok(0), str::parse).ok()?;
        if year.len() == 4
            && parts.next().is_none()
            && (0..=12).contains(&month)
            && (0..=31).contains(&day)
        {
            return Some((0, year.parse::<i64>().ok()? * 400 + month * 32 + day));
        }
        return None;
    }
    let lower = text.to_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let year = tokens
        .iter()
        .find_map(|t| (t.len() == 4).then(|| t.parse::<i64>().ok()).flatten());
    if let Some(month) = tokens.iter().find_map(|t| {
        MONTHS
            .iter()
            .position(|m| t.len() >= 3 && m.starts_with(t) && t.len() <= m.len())
    }) {
        return Some((1, year.unwrap_or(0) * 100 + month as i64));
    }
    if let [day] = tokens.as_slice()
        && let Some(day) = WEEKDAYS
            .iter()
            .position(|d| day.len() >= 3 && d.starts_with(day) && day.len() <= d.len())
    {
        return Some((2, day as i64));
    }
    if let [quarter, ..] = tokens.as_slice()
        && let Some(q) = quarter
            .strip_prefix('q')
            .and_then(|rest| rest.parse::<i64>().ok())
        && (1..=4).contains(&q)
        && tokens[1..].iter().all(|t| t.parse::<i64>().is_ok())
    {
        return Some((3, year.unwrap_or(0) * 10 + q));
    }
    None
}

fn reject_unknown_top_level_fields(value: &Value) -> Result<(), VisualizationError> {
    let object = value
        .as_object()
        .ok_or_else(|| VisualizationError::InvalidJson("top level must be an object".into()))?;
    let kind = object
        .get("type")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| VisualizationError::InvalidJson("missing or non-string `type`".into()))?;
    let variant = match kind {
        "bar" => &[
            "version", "title", "summary", "type", "bars", "x_label", "y_label", "unit",
        ][..],
        "heatmap" => &[
            "version", "title", "summary", "type", "x_labels", "y_labels", "values", "unit",
        ][..],
        "treemap" => &["version", "title", "summary", "type", "items", "unit"][..],
        "mockup" => &["version", "title", "summary", "type", "nodes"][..],
        "line" => &[
            "version", "title", "summary", "type", "x_labels", "series", "area", "x_label",
            "y_label", "unit",
        ][..],
        "donut" => &["version", "title", "summary", "type", "parts", "unit"][..],
        "stats" => &["version", "title", "summary", "type", "tiles"][..],
        "table" => &["version", "title", "summary", "type", "columns", "rows"][..],
        "timeline" => &[
            "version", "title", "summary", "type", "events", "ticks", "unit",
        ][..],
        "flow" => &["version", "title", "summary", "type", "nodes", "edges"][..],
        "layers" => &["version", "title", "summary", "type", "layers"][..],
        other => {
            return Err(VisualizationError::InvalidJson(format!(
                "unsupported visualization type `{other}`"
            )));
        }
    };
    if let Some(field) = object
        .keys()
        .find(|field| !variant.contains(&field.as_str()))
    {
        // Name what the type does take, so the mistake reads at a glance.
        let takes = variant[4..]
            .iter()
            .map(|f| format!("`{f}`"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(VisualizationError::InvalidJson(format!(
            "unknown field `{field}` (a {kind} takes {takes})"
        )));
    }
    Ok(())
}

fn validate_node(
    node: &MockNode,
    depth: usize,
    in_frame: bool,
    count: &mut usize,
    path: &str,
) -> Result<(), VisualizationError> {
    if depth > MAX_MOCK_DEPTH {
        return invalid(format!(
            "{path} exceeds maximum mockup depth {MAX_MOCK_DEPTH}"
        ));
    }
    *count += 1;
    if *count > MAX_MARKS {
        return invalid(format!("mockup has more than {MAX_MARKS} nodes"));
    }
    if let Some(value) = &node.text {
        text(&format!("{path}.text"), value, false)?;
    }
    optional_text(&format!("{path}.value"), &node.value)?;

    if !node.kind.is_container() && !node.children.is_empty() {
        return invalid(format!("{path} leaf node cannot have children"));
    }
    if node.device.is_some() != (node.kind == MockNodeKind::Frame) {
        return invalid(format!(
            "{path} `device` belongs on a frame, and every frame needs one"
        ));
    }
    let no_value = |what: &str| -> Result<(), VisualizationError> {
        if node.value.is_some() {
            return invalid(format!("{path} {what} cannot have a value"));
        }
        Ok(())
    };
    match node.kind {
        MockNodeKind::Row | MockNodeKind::Column => {
            if node.text.is_some() || node.value.is_some() {
                return invalid(format!("{path} row/column cannot have text or value"));
            }
        }
        MockNodeKind::Card | MockNodeKind::List | MockNodeKind::Nav => no_value("container")?,
        MockNodeKind::Frame => {
            no_value("frame")?;
            if in_frame {
                return invalid(format!("{path} frames cannot nest"));
            }
        }
        MockNodeKind::Tabs => {
            if node.text.is_some() {
                return invalid(format!("{path} tabs take their labels from text children"));
            }
            if node.children.is_empty() || node.children.len() > MAX_TABS {
                return invalid(format!("{path} tabs need 1 to {MAX_TABS} text children"));
            }
            if node
                .children
                .iter()
                .any(|child| child.kind != MockNodeKind::Text)
            {
                return invalid(format!("{path} tabs children must be text nodes"));
            }
            if let Some(active) = &node.value
                && !node
                    .children
                    .iter()
                    .any(|child| child.text.as_ref() == Some(active))
            {
                return invalid(format!("{path}.value must name one of its tabs"));
            }
        }
        MockNodeKind::Text | MockNodeKind::Button | MockNodeKind::Badge => {
            required(&node.text, &format!("{path}.text"))?
        }
        MockNodeKind::Metric => {
            required(&node.text, &format!("{path}.text"))?;
            required(&node.value, &format!("{path}.value"))?;
        }
        MockNodeKind::Input => required(&node.text, &format!("{path}.text"))?,
        MockNodeKind::Toggle => {
            required(&node.text, &format!("{path}.text"))?;
            if node
                .value
                .as_deref()
                .is_some_and(|v| v != "on" && v != "off")
            {
                return invalid(format!("{path}.value must be `on` or `off`"));
            }
        }
        MockNodeKind::Progress => {
            if node.value.as_deref().and_then(progress_fraction).is_none() {
                return invalid(format!("{path}.value must be a percentage from 0 to 100"));
            }
        }
        MockNodeKind::Avatar => {
            required(&node.text, &format!("{path}.text"))?;
            no_value("avatar")?;
        }
        MockNodeKind::Image => {
            // A placeholder only: its value picks a shape, never a source.
            if node
                .value
                .as_deref()
                .is_some_and(|v| !IMAGE_SHAPES.contains(&v))
            {
                return invalid(format!(
                    "{path}.value must be one of {}",
                    IMAGE_SHAPES.join(", ")
                ));
            }
        }
        MockNodeKind::Divider => {
            if node.text.is_some() || node.value.is_some() {
                return invalid(format!("{path} divider cannot have text or value"));
            }
        }
    }
    let in_frame = in_frame || node.kind == MockNodeKind::Frame;
    for (index, child) in node.children.iter().enumerate() {
        validate_node(
            child,
            depth + 1,
            in_frame,
            count,
            &format!("{path}.children[{index}]"),
        )?;
    }
    Ok(())
}

fn dataset(name: &str, len: usize) -> Result<(), VisualizationError> {
    if len == 0 {
        return invalid(format!("{name} dataset must be nonempty"));
    }
    if len > MAX_MARKS {
        return invalid(format!(
            "{name} dataset has {len} marks; maximum is {MAX_MARKS}"
        ));
    }
    Ok(())
}

fn text(field: &str, value: &str, required: bool) -> Result<(), VisualizationError> {
    let length = value.chars().count();
    if required && value.trim().is_empty() {
        return invalid(format!("{field} must be nonempty"));
    }
    if length > MAX_TEXT_CHARS {
        return invalid(format!(
            "{field} is {length} characters; maximum is {MAX_TEXT_CHARS}"
        ));
    }
    if value.chars().any(char::is_control) {
        return invalid(format!("{field} contains a control character"));
    }
    Ok(())
}

fn optional_text(field: &str, value: &Option<String>) -> Result<(), VisualizationError> {
    if let Some(value) = value {
        text(field, value, true)?;
    }
    Ok(())
}

/// A short required string: stat values, units, ids, lane and group names.
fn short(field: &str, value: &str) -> Result<(), VisualizationError> {
    text(field, value, true)?;
    let length = value.chars().count();
    if length > MAX_SHORT_CHARS {
        return invalid(format!(
            "{field} is {length} characters; maximum is {MAX_SHORT_CHARS}"
        ));
    }
    Ok(())
}

fn short_opt(field: &str, value: &Option<String>) -> Result<(), VisualizationError> {
    if let Some(value) = value {
        short(field, value)?;
    }
    Ok(())
}

/// Every label in `values` bounded; `brief` ones to `MAX_SHORT_CHARS`. One may be blank: a
/// table's corner often is.
fn labels(field: &str, values: &[String], brief: bool) -> Result<(), VisualizationError> {
    for (index, value) in values.iter().enumerate() {
        let field = format!("{field}[{index}]");
        text(&field, value, false)?;
        if brief && value.chars().count() > MAX_SHORT_CHARS {
            return invalid(format!("{field} is over {MAX_SHORT_CHARS} characters"));
        }
    }
    Ok(())
}

/// Flow node ids: short words a renderer never shows, so letters, digits, `-` and `_` only.
fn identifier(field: &str, value: &str) -> Result<(), VisualizationError> {
    short(field, value)?;
    if !value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return invalid(format!("{field} may use only letters, digits, `-` and `_`"));
    }
    Ok(())
}

/// A timeline position as a number on its axis: itself, or its tick's index. Numbers and
/// ticks don't mix, and a tick must be one of `ticks`.
fn time_point(
    field: &str,
    point: &TimePoint,
    ticks: Option<&[String]>,
) -> Result<f64, VisualizationError> {
    match (point, ticks) {
        (TimePoint::Number(value), None) => {
            number(field, *value)?;
            Ok(*value)
        }
        (TimePoint::Tick(tick), Some(ticks)) => match ticks.iter().position(|t| t == tick) {
            Some(index) => Ok(index as f64),
            None => invalid(format!("{field} `{tick}` is not one of the ticks")),
        },
        (TimePoint::Number(_), Some(_)) => {
            invalid(format!("{field} must name a tick when `ticks` is set"))
        }
        (TimePoint::Tick(_), None) => invalid(format!(
            "{field} is a string, so the timeline needs `ticks`"
        )),
    }
}

fn required(value: &Option<String>, field: &str) -> Result<(), VisualizationError> {
    if value.is_none() {
        return invalid(format!("{field} is required"));
    }
    Ok(())
}

fn number(field: &str, value: f64) -> Result<(), VisualizationError> {
    if !value.is_finite() || value.abs() > MAX_ABS_VALUE {
        return invalid(format!(
            "{field} must be finite and between -{MAX_ABS_VALUE} and {MAX_ABS_VALUE}"
        ));
    }
    Ok(())
}

/// A number, or a gap where there is none.
fn point(field: &str, value: Option<f64>) -> Result<(), VisualizationError> {
    match value {
        Some(value) => number(field, value),
        None => invalid(format!("{field} has no value")),
    }
}

fn invalid<T>(message: impl Into<String>) -> Result<T, VisualizationError> {
    Err(VisualizationError::Invalid(message.into()))
}

#[cfg(test)]
mod broken;
#[cfg(test)]
mod tests;
