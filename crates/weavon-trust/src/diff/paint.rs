use weavon_cos::{CosDoc, Dict, Indirect, Name, Object, Page, PdfString, Rect, StreamRef};

use super::font::Font;
use super::geometry::{Extent, IDENTITY, Matrix, apply, overlap, product, scale};
use crate::budget::Budget;
use crate::error::{Result, TrustError};
use crate::lexer::{Lexer, Token, is_whitespace, string_bytes};

const MAX_FORM_DEPTH: usize = 8;
const MAX_SAVED_STATES: usize = 256;
pub(super) const SEE_THROUGH_OPACITY: f64 = 0.6;
const MAX_VEILS: usize = 64;
pub(super) const THIN_LINE: f64 = 4.0;
const ROUND_SHAPE_CURVES: usize = 4;
const THIN_SHARE: f64 = 0.4;

#[derive(Debug, Default)]
pub(super) struct Paint {
    pub(super) text: Option<String>,
    pub(super) covers_all: bool,
    pub(super) veils: Vec<Veil>,
    is_opaque: bool,
    has_plain_text: bool,
    thin_area: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Veil {
    pub(super) extent: Extent,
    pub(super) opacity: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Drawing {
    extent: Extent,
    curves: usize,
}

impl Drawing {
    pub(super) fn shows_in(&self, area: Rect) -> bool {
        let is_background = self.curves <= ROUND_SHAPE_CURVES && self.extent.covers(area);
        !is_background && self.extent.rect().is_none_or(|rect| overlap(rect, area))
    }
}

impl Paint {
    pub(super) fn is_empty(&self) -> bool {
        !self.is_opaque && !self.has_plain_text && self.veils.is_empty() && self.thin_area == 0.0
    }

    pub(super) fn hides(&self, rect: Rect) -> bool {
        self.hides_more_than_text(rect) || self.has_plain_text
    }

    pub(super) fn hides_more_than_text(&self, rect: Rect) -> bool {
        let [x0, y0, x1, y1] = rect.coords();
        self.is_opaque || self.thin_area > THIN_SHARE * (x1 - x0) * (y1 - y0)
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Color([f64; 3]);

impl Color {
    pub(super) fn from_components(components: &[f64]) -> Option<Self> {
        match *components {
            [gray] => Some(Color([gray; 3])),
            [red, green, blue] => Some(Color([red, green, blue])),
            [cyan, magenta, yellow, black] => {
                Some(Color([cyan, magenta, yellow].map(|ink| 1.0 - ink - black)))
            }
            _ => None,
        }
    }

    fn is_dark(self) -> bool {
        let Color([red, green, blue]) = self;
        0.3 * red + 0.59 * green + 0.11 * blue <= 0.5
    }

    fn is_highlight(self) -> bool {
        self.0.iter().any(|&component| component >= 0.5)
    }

    pub(super) fn is_white(self) -> bool {
        self.0.iter().all(|&component| component >= 0.8)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Space {
    Device,
    Profile,
    Other,
}

#[derive(Clone, Copy)]
struct Ink {
    space: Space,
    color: Option<Color>,
    opacity: f64,
}

impl Ink {
    fn set_space(&mut self, space: Space) {
        self.space = space;
        self.color = None;
    }

    fn set_device_color(&mut self, components: &[f64]) {
        self.space = Space::Device;
        self.set_color(components);
    }

    fn set_color(&mut self, components: &[f64]) {
        self.color = match self.space {
            Space::Device | Space::Profile => Color::from_components(components),
            Space::Other => None,
        };
    }
}

#[derive(Clone, Copy)]
struct State {
    matrix: Matrix,
    line_width: f64,
    fill: Ink,
    stroke: Ink,
    multiplies: bool,
    is_partial: bool,
    font: Font,
    font_size: f64,
    text_scale: f64,
    is_only_filled: bool,
}

impl State {
    fn new(matrix: Matrix) -> Self {
        let black = Ink {
            space: Space::Device,
            color: Some(Color([0.0; 3])),
            opacity: 1.0,
        };
        State {
            matrix,
            line_width: 1.0,
            fill: black,
            stroke: black,
            multiplies: false,
            is_partial: false,
            font: Font::UNKNOWN,
            font_size: 0.0,
            text_scale: 1.0,
            is_only_filled: true,
        }
    }
}

pub(super) fn appearances(
    doc: &CosDoc<'_>,
    annotation: &Dict,
    budget: &mut Budget,
) -> Result<Vec<StreamRef>> {
    let appearance = budget.dict(doc, annotation.get(b"AP"))?;
    let Some(normal) = appearance.as_ref().and_then(|look| look.get(b"N")) else {
        return Ok(Vec::new());
    };
    let normal = budget.resolve(doc, normal)?;
    if let Some(stream) = normal.as_stream() {
        return Ok(vec![stream.clone()]);
    }
    let state = annotation.get_name(b"AS");
    let mut found = Vec::new();
    for (name, stream) in normal.dict().into_iter().flat_map(Dict::iter) {
        if state.is_none_or(|state| state == name) {
            found.extend(budget.resolve(doc, stream)?.as_stream().cloned());
        }
    }
    Ok(found)
}

pub(super) fn paint(
    doc: &CosDoc<'_>,
    annotation: &Dict,
    rect: Rect,
    budget: &mut Budget,
) -> Result<Paint> {
    let [x0, y0, x1, y1] = rect.coords();
    let streams = appearances(doc, annotation, budget)?;
    let mut painter = Painter::new(doc, budget, Some(rect));
    for stream in streams {
        let matrix = painter.matrix_of(&stream.dict)?;
        let bounds = painter.budget.numbers(doc, stream.dict.get(b"BBox"))?;
        let bounds: [f64; 4] = bounds.try_into().unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let Some(extent) = Extent::of_box(bounds, matrix) else {
            continue;
        };
        let [width, height] = extent.size();
        let [low_x, low_y] = extent.low;
        let (across, up) = ((x1 - x0) / width, (y1 - y0) / height);
        let to_rect = [across, 0.0, 0.0, up, x0 - low_x * across, y0 - low_y * up];
        let state = State {
            is_partial: annotation.get(b"OC").is_some(),
            ..State::new(product(matrix, to_rect))
        };
        painter.stream(&stream, &Dict::new(), state, 0)?;
    }
    Ok(painter.paint)
}

pub(super) fn drawings(doc: &CosDoc<'_>, page: &Page, budget: &mut Budget) -> Result<Vec<Drawing>> {
    let contents = page.get(b"Contents");
    let mut parts = budget.array(doc, contents)?;
    if parts.is_empty() {
        parts.extend(contents.cloned());
    }
    let mut painter = Painter::new(doc, budget, None);
    let mut content = Vec::new();
    for part in parts {
        if let Some(stream) = painter.budget.resolve(doc, &part)?.as_stream() {
            content.extend(painter.decode(stream)?.unwrap_or_default());
            content.push(b'\n');
        }
    }
    let resources = painter.budget.dict(doc, page.get(b"Resources"))?;
    let resources = resources.unwrap_or_default();
    painter.content(&content, &resources, State::new(IDENTITY), 0)?;
    Ok(painter.drawings)
}

struct Painter<'d, 's> {
    doc: &'d CosDoc<'s>,
    budget: &'d mut Budget,
    rect: Option<Rect>,
    has_layers: bool,
    paint: Paint,
    drawings: Vec<Drawing>,
}

#[derive(Default)]
struct Path {
    points: Vec<[f64; 2]>,
    curves: usize,
}

impl<'d, 's> Painter<'d, 's> {
    fn new(doc: &'d CosDoc<'s>, budget: &'d mut Budget, rect: Option<Rect>) -> Self {
        Painter {
            doc,
            budget,
            rect,
            has_layers: false,
            paint: Paint {
                text: Some(String::new()),
                ..Paint::default()
            },
            drawings: Vec::new(),
        }
    }

    fn matrix_of(&mut self, form: &Dict) -> Result<Matrix> {
        let numbers = self.budget.numbers(self.doc, form.get(b"Matrix"))?;
        Ok(numbers.try_into().unwrap_or(IDENTITY))
    }

    fn give_up(&mut self) {
        self.paint.is_opaque = true;
        self.paint.text = None;
    }

    fn decode(&mut self, stream: &StreamRef) -> Result<Option<Vec<u8>>> {
        match self.doc.decode_stream(stream).map_err(TrustError::from) {
            Err(error) if error.is_damage() => Ok(None),
            content => {
                let content = content?;
                self.budget.take(content.len())?;
                Ok(Some(content))
            }
        }
    }

    fn stream(
        &mut self,
        stream: &StreamRef,
        outer: &Dict,
        state: State,
        depth: usize,
    ) -> Result<()> {
        let Some(content) = self.decode(stream)? else {
            self.give_up();
            return Ok(());
        };
        let own = self.budget.dict(self.doc, stream.dict.get(b"Resources"))?;
        self.content(&content, own.as_ref().unwrap_or(outer), state, depth)
    }

    fn content(
        &mut self,
        content: &[u8],
        resources: &Dict,
        mut state: State,
        depth: usize,
    ) -> Result<()> {
        let mut saved: Vec<State> = Vec::new();
        let mut operands: Vec<f64> = Vec::new();
        let mut names: Vec<Vec<u8>> = Vec::new();
        let mut text: Vec<u8> = Vec::new();
        let mut path = Path::default();
        let mut lexer = Lexer::new(content, 0);
        while let Some((place, token)) = lexer.next() {
            let operator = match token {
                Token::Name(name) => {
                    names.push(name);
                    continue;
                }
                Token::HexString | Token::LiteralString => {
                    text.extend(string_bytes(&content[place]));
                    continue;
                }
                Token::Word(word) => match number(word) {
                    Some(number) => {
                        operands.push(number);
                        continue;
                    }
                    None => word,
                },
                _ => continue,
            };
            let name = names.last().map(Vec::as_slice).unwrap_or_default();
            match operator {
                b"q" if saved.len() == MAX_SAVED_STATES => {
                    self.give_up();
                    return Ok(());
                }
                b"q" => saved.push(state),
                b"Q" => state = saved.pop().unwrap_or(state),
                b"cm" => {
                    if let Ok(matrix) = operands[..].try_into() {
                        state.matrix = product(matrix, state.matrix);
                    }
                }
                b"w" => state.line_width = operands.last().copied().unwrap_or(1.0),
                b"gs" => {
                    let entry = self.resource(resources, b"ExtGState", name)?;
                    self.graphics_state(&entry.unwrap_or_default(), &mut state)?;
                }
                b"m" | b"l" | b"c" | b"v" | b"y" => {
                    let (points, _) = operands.as_chunks::<2>();
                    let points = points.iter().map(|&point| apply(state.matrix, point));
                    path.points.extend(points);
                    path.curves += usize::from(matches!(operator, b"c" | b"v" | b"y"));
                }
                b"re" => {
                    if let [x, y, width, height] = operands[..] {
                        let (right, top) = (x + width, y + height);
                        let corners = [[x, y], [right, y], [right, top], [x, top], [x, y]];
                        let corners = corners.map(|corner| apply(state.matrix, corner));
                        path.points.extend(corners);
                    }
                }
                b"W" | b"W*" => state.is_partial = true,
                b"BDC" => self.has_layers = true,
                b"g" | b"rg" | b"k" => state.fill.set_device_color(&operands),
                b"G" | b"RG" | b"K" => state.stroke.set_device_color(&operands),
                b"cs" => state.fill.set_space(self.space(resources, name)?),
                b"CS" => state.stroke.set_space(self.space(resources, name)?),
                b"sc" | b"scn" => state.fill.set_color(&operands),
                b"SC" | b"SCN" => state.stroke.set_color(&operands),
                b"f" | b"F" | b"f*" => self.fill(&path, &state),
                b"B" | b"B*" | b"b" | b"b*" => {
                    self.fill(&path, &state);
                    self.stroke(&path, &state);
                }
                b"S" | b"s" => self.stroke(&path, &state),
                b"Tf" => {
                    let font = self.resource(resources, b"Font", name)?;
                    state.font = match &font {
                        Some(font) => Font::read(self.doc, font, self.budget)?,
                        None => Font::UNKNOWN,
                    };
                    state.font_size = operands.last().copied().unwrap_or_default();
                }
                b"BT" => state.text_scale = 1.0,
                b"Tm" => {
                    let matrix = operands[..].try_into().unwrap_or(IDENTITY);
                    state.text_scale = scale(matrix);
                }
                b"Tr" => state.is_only_filled = operands == [0.0],
                b"Tj" | b"TJ" | b"'" | b"\"" => self.show(&text, &state),
                b"sh" => self.image(&state),
                b"BI" => {
                    self.give_up();
                    let Some(end) = end_of_image(content, lexer.at()) else {
                        return Ok(());
                    };
                    lexer.seek(end);
                }
                b"Do" => self.object(resources, name, state, depth)?,
                _ => {}
            }
            if matches!(
                operator,
                b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"S" | b"s" | b"n"
            ) {
                path = Path::default();
            }
            operands.clear();
            names.clear();
            text.clear();
        }
        Ok(())
    }

    fn resource(&mut self, resources: &Dict, category: &[u8], name: &[u8]) -> Result<Option<Dict>> {
        let entries = self.budget.dict(self.doc, resources.get(category))?;
        let entry = entries.as_ref().and_then(|entries| entries.get(name));
        self.budget.dict(self.doc, entry)
    }

    fn space(&mut self, resources: &Dict, name: &[u8]) -> Result<Space> {
        if matches!(name, b"DeviceGray" | b"DeviceRGB" | b"DeviceCMYK") {
            return Ok(Space::Device);
        }
        let spaces = self.budget.dict(self.doc, resources.get(b"ColorSpace"))?;
        let space = spaces.as_ref().and_then(|spaces| spaces.get(name));
        let space = self.budget.array(self.doc, space)?;
        let family = space.first().and_then(Object::as_name).map(Name::as_bytes);
        Ok(match family {
            Some(b"ICCBased" | b"CalRGB" | b"CalGray") => Space::Profile,
            _ => Space::Other,
        })
    }

    fn object(
        &mut self,
        resources: &Dict,
        name: &[u8],
        mut state: State,
        depth: usize,
    ) -> Result<()> {
        let objects = self.budget.dict(self.doc, resources.get(b"XObject"))?;
        let object = objects.as_ref().and_then(|objects| objects.get(name));
        let object = object
            .map(|object| self.budget.resolve(self.doc, object))
            .transpose()?;
        match object.as_ref().and_then(Indirect::as_stream) {
            Some(form) if form.dict.has_name(b"Subtype", b"Form") => {
                if depth == MAX_FORM_DEPTH {
                    self.give_up();
                    return Ok(());
                }
                state.matrix = product(self.matrix_of(&form.dict)?, state.matrix);
                state.is_partial = true;
                self.stream(form, resources, state, depth + 1)?;
            }
            // A reader can find a missing object in the resources of the page.
            _ => self.image(&state),
        }
        Ok(())
    }

    fn graphics_state(&mut self, entry: &Dict, state: &mut State) -> Result<()> {
        if let Some(blend_mode) = entry.get(b"BM") {
            let modes = self.budget.array(self.doc, Some(blend_mode))?;
            let first = modes.first().unwrap_or(blend_mode);
            state.multiplies = first
                .as_name()
                .is_some_and(|name| matches!(name.as_bytes(), b"Multiply" | b"Darken"));
        }
        let number = |key: &[u8]| entry.get(key).and_then(Object::as_number);
        state.fill.opacity = number(b"ca").unwrap_or(state.fill.opacity);
        state.stroke.opacity = number(b"CA").unwrap_or(state.stroke.opacity);
        state.line_width = number(b"LW").unwrap_or(state.line_width);
        state.is_partial |= entry.get(b"SMask").is_some();
        if entry.get(b"Font").is_some() {
            state.font = Font::UNKNOWN;
        }
        Ok(())
    }

    fn draw(&mut self, path: &Path) -> Option<Extent> {
        let extent = Extent::of(path.points.iter().copied())?;
        if path.curves > 0 {
            let curves = path.curves;
            self.drawings.push(Drawing { extent, curves });
        }
        Some(extent)
    }

    fn fill(&mut self, path: &Path, state: &State) {
        let Some(extent) = self.draw(path) else {
            return;
        };
        let [width, height] = extent.size();
        if width.min(height) <= THIN_LINE {
            self.thin(state.fill, width * height);
        } else if self.shape(extent, state.fill, state) {
            let is_rectangle = path.points.len() == 5
                && path.points.windows(2).all(|side| {
                    let [[x0, y0], [x1, y1]] = [side[0], side[1]];
                    x0 == x1 || y0 == y1
                });
            self.paint.covers_all |= is_rectangle
                && !state.is_partial
                && !self.has_layers
                && state.fill.space == Space::Device
                && state.fill.opacity >= 1.0
                && self.rect.is_some_and(|rect| extent.covers(rect));
        }
    }

    fn stroke(&mut self, path: &Path, state: &State) {
        let Some(extent) = self.draw(path) else {
            return;
        };
        let width = state.line_width * scale(state.matrix);
        if width <= THIN_LINE {
            let len: f64 = path
                .points
                .windows(2)
                .map(|line| (line[1][0] - line[0][0]).hypot(line[1][1] - line[0][1]))
                .sum();
            self.thin(state.stroke, width * len);
        } else {
            let Extent { low, high } = extent;
            let outer = Extent {
                low: low.map(|at| at - width),
                high: high.map(|at| at + width),
            };
            self.shape(outer, state.stroke, state);
        }
    }

    fn shape(&mut self, extent: Extent, ink: Ink, state: &State) -> bool {
        if state.multiplies && ink.color.is_some_and(Color::is_highlight) {
            return false;
        }
        if ink.opacity <= SEE_THROUGH_OPACITY && self.paint.veils.len() < MAX_VEILS {
            let opacity = ink.opacity;
            self.paint.veils.push(Veil { extent, opacity });
            return false;
        }
        self.paint.is_opaque = true;
        true
    }

    fn thin(&mut self, ink: Ink, area: f64) {
        self.paint.is_opaque |= ink.color.is_none_or(Color::is_white);
        self.paint.thin_area += area;
    }

    fn image(&mut self, state: &State) {
        let ink = Ink {
            color: None,
            ..state.fill
        };
        let Some(rect) = self.rect else {
            return;
        };
        let [x0, y0, x1, y1] = rect.coords();
        let whole = Extent {
            low: [x0, y0],
            high: [x1, y1],
        };
        self.shape(whole, ink, state);
    }

    fn show(&mut self, bytes: &[u8], state: &State) {
        if bytes.is_empty() {
            return;
        }
        let height = self.rect.map_or(0.0, |rect| {
            let [_, y0, _, y1] = rect.coords();
            y1 - y0
        });
        let size = state.font_size.abs() * state.text_scale * scale(state.matrix);
        let is_plain = state.font.is_plain(bytes)
            && state.fill.space == Space::Device
            && state.fill.color.is_some_and(Color::is_dark)
            && state.is_only_filled
            && size <= height;
        match is_plain {
            true => self.paint.has_plain_text = true,
            false => self.paint.is_opaque = true,
        }
        match &mut self.paint.text {
            Some(text) if state.font.has_letters(bytes) => {
                text.push_str(&PdfString::literal(bytes).to_text());
            }
            text => *text = None,
        }
    }
}

fn end_of_image(content: &[u8], start: usize) -> Option<usize> {
    let is_end = |window: &[u8]| {
        is_whitespace(window[0]) && window[1..3] == *b"EI" && is_whitespace(window[3])
    };
    let at = content[start..].windows(4).position(is_end)?;
    Some(start + at + 3)
}

fn number(word: &[u8]) -> Option<f64> {
    let first = word.first()?;
    if !matches!(first, b'0'..=b'9' | b'+' | b'-' | b'.') {
        return None;
    }
    std::str::from_utf8(word).ok()?.parse().ok()
}
