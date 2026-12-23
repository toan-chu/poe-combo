//! Soft shapes under one light from the top left: covers that stand above the picture, wells sunk
//! into them for the figures, and buttons with a lamp inside.
//!
//! A cover has no color of its own. The picture shows through, and only its rim and its shadow
//! tell that it is there.

use crate::appearance::{GOLD, TEXT};
use eframe::egui::{
    Align, Color32, Context, CursorIcon, Frame, Galley, Id, Label, Layout, Margin, Mesh, Pos2,
    Rangef, Rect, Response, RichText, Role, Sense, Shape, Stroke, StrokeKind, TextEdit, TextStyle,
    TextWrapMode, TextureId, Ui, UiBuilder, Vec2, Widget, WidgetInfo, WidgetText,
    emath::easing,
    epaint::{CircleShape, RectShape},
    lerp,
    load::SizedTexture,
    pos2, vec2,
};
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, TAU};
use std::sync::{Arc, LazyLock};

/// How round the corners of a cover and of a well are.
pub const COVER: f32 = 18.0;
pub const WELL: f32 = 12.0;

/// The shadow of text on a cover.
pub const SHADE: Color32 = Color32::from_black_alpha(120);
/// What is written on a lamp that is lit.
pub const INK: Color32 = Color32::from_rgb(32, 21, 13);
/// The rim of a lamp that is lit.
const GLASS: Color32 = Color32::from_rgb(255, 227, 173);
/// A lamp that is lit, from its top to its bottom.
const LIT: [Color32; 2] = [Color32::from_rgb(255, 240, 212), GOLD];
/// The dark glass of a button at rest.
const REST: [Color32; 2] = [
    Color32::from_rgba_premultiplied(27, 25, 25, 208),
    Color32::from_rgba_premultiplied(12, 13, 16, 218),
];
/// A button follows the pointer within this many seconds.
const FOLLOW: f32 = 0.14;
/// The light gets from one button to the next within this many.
const SLIDE: f32 = 0.34;

/// Points in each corner of an edge, and in all of it.
const TURN: usize = 8;
const EDGE: usize = 4 * TURN;

fn black(alpha: f32) -> Color32 {
    Color32::from_black_alpha(alpha.clamp(0.0, 255.0) as u8)
}

fn white(alpha: f32) -> Color32 {
    Color32::from_white_alpha(alpha.clamp(0.0, 255.0) as u8)
}

/// 1 where an edge faces the light, 0 where it lies across or turns away.
fn to_light(faces: Vec2) -> f32 {
    (-(faces.x + faces.y) * FRAC_1_SQRT_2).max(0.0)
}

fn from_light(faces: Vec2) -> f32 {
    to_light(-faces)
}

/// Which way each point of an edge faces, corner by corner from the bottom right, clockwise.
static FACES: LazyLock<[Vec2; EDGE]> = LazyLock::new(|| {
    std::array::from_fn(|n| {
        let turned = (n % TURN) as f32 / (TURN - 1) as f32;
        Vec2::angled(FRAC_PI_2 * ((n / TURN) as f32 + turned))
    })
});

/// The points of the edge of a rounded rectangle, moved outwards.
fn edge(place: Rect, radius: f32, outwards: f32) -> impl Iterator<Item = (Pos2, Vec2)> {
    let outwards = outwards.max(-place.size().min_elem() / 2.0);
    let place = place.expand(outwards);
    let radius = (radius + outwards).clamp(0.0, place.size().min_elem().max(0.0) / 2.0);
    // The middles that the corners turn around.
    let inner = place.shrink(radius);
    let middles = [
        inner.right_bottom(),
        inner.left_bottom(),
        inner.left_top(),
        inner.right_top(),
    ];
    let points = FACES.iter().enumerate();
    points.map(move |(n, faces)| (middles[n / TURN] + radius * *faces, *faces))
}

/// Rings around a rounded rectangle, each at a distance from its edge and with a strength from 0
/// to 1. Between two rings the color blends.
fn rings(
    place: Rect,
    radius: f32,
    steps: &[(f32, f32)],
    color: impl Fn(Pos2, Vec2) -> Color32,
) -> Mesh {
    let mut mesh = Mesh::default();
    mesh.reserve_vertices(steps.len() * EDGE + 1);
    mesh.reserve_triangles(2 * steps.len() * EDGE);
    for (outwards, strength) in steps {
        for (pos, faces) in edge(place, radius, *outwards) {
            mesh.colored_vertex(pos, color(pos, faces).gamma_multiply(*strength));
        }
    }
    for ring in 1..steps.len() {
        let (inner, outer) = ((ring - 1) * EDGE, ring * EDGE);
        for n in 0..EDGE {
            let next = (n + 1) % EDGE;
            let [a, b, c, d] = [inner + n, inner + next, outer + n, outer + next].map(|n| n as u32);
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(c, b, d);
        }
    }
    mesh
}

/// Strongest at the edge and gone after `width`, outside of it for a positive one, else inside.
fn fading(place: Rect, radius: f32, width: f32, color: impl Fn(Vec2) -> Color32) -> Shape {
    let steps = [
        // Begins a little beyond the edge, so that no gap shows along it.
        (-0.6 * width.signum(), 0.0),
        (0.2 * width.signum(), 1.0),
        (0.25 * width, 0.58),
        (0.45 * width, 0.30),
        (0.7 * width, 0.09),
        (width, 0.0),
    ];
    Shape::mesh(rings(place, radius, &steps, |_, faces| color(faces)))
}

/// A line just inside the edge.
fn rim(place: Rect, radius: f32, width: f32, color: impl Fn(Vec2) -> Color32) -> Shape {
    let steps = [
        (0.35, 0.0),
        (-0.25, 1.0),
        (0.25 - width, 1.0),
        (-0.35 - width, 0.0),
    ];
    Shape::mesh(rings(place, radius, &steps, |_, faces| color(faces)))
}

/// Everything inside the edge, from one color at the top to another at the bottom.
fn filled(place: Rect, radius: f32, [top, bottom]: [Color32; 2]) -> Shape {
    let color = |pos: Pos2| {
        let way = (pos.y - place.top()) / place.height();
        top.lerp_to_gamma(bottom, way.clamp(0.0, 1.0))
    };
    let mut mesh = rings(place, radius, &[(-0.5, 1.0), (0.5, 0.0)], |pos, _| {
        color(pos)
    });
    let middle = mesh.vertices.len() as u32;
    mesh.colored_vertex(place.center(), color(place.center()));
    for n in 0..EDGE as u32 {
        mesh.add_triangle(middle, n, (n + 1) % EDGE as u32);
    }
    Shape::mesh(mesh)
}

/// A cover standing above what is behind it.
pub fn cover_shape(place: Rect) -> Shape {
    let radius = COVER.min(place.height() / 2.0);
    Shape::Vec(vec![
        fading(place, radius, 20.0, |faces| {
            black(45.0 + 160.0 * from_light(faces))
        }),
        fading(place, radius, 7.0, |faces| white(28.0 * to_light(faces))),
        filled(place, radius, [white(16.0), white(3.0)]),
        fading(place, radius, -12.0, |faces| white(22.0 * to_light(faces))),
        rim(place, radius, 1.0, |faces| {
            white(24.0 + 110.0 * to_light(faces))
        }),
    ])
}

/// A place sunk into a cover. Dark enough to read figures over any part of the picture.
pub fn well_shape(place: Rect, radius: f32) -> Shape {
    let radius = radius.min(place.height() / 2.0);
    Shape::Vec(vec![
        filled(place, radius, [black(132.0), black(108.0)]),
        fading(place, radius, -11.0, |faces| {
            black(40.0 + 200.0 * to_light(faces))
        }),
        rim(place, radius, 1.0, |faces| white(62.0 * from_light(faces))),
    ])
}

/// A low cover on the floor of a well, such as the line a group begins with.
pub fn strip_shape(place: Rect) -> Shape {
    let radius = WELL.min(place.height() / 2.0);
    Shape::Vec(vec![
        filled(place, radius, [white(26.0), white(12.0)]),
        rim(place, radius, 1.0, |faces| {
            white(14.0 + 40.0 * to_light(faces))
        }),
    ])
}

/// A light around something, as wide as `width`.
fn glow(place: Rect, radius: f32, width: f32, color: Color32) -> Shape {
    fading(place, radius, width, |_| color)
}

/// Part of a circle, from an angle on, clockwise.
pub fn arc(center: Pos2, radius: f32, from: f32, turn: f32) -> Vec<Pos2> {
    let steps = (turn.abs() / TAU * 72.0).ceil().max(1.0) as usize;
    let angle = |step: usize| from + turn * step as f32 / steps as f32;
    let at = |step| center + radius * Vec2::angled(angle(step));
    (0..=steps).map(at).collect()
}

/// How a button looks right now, each part from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub lit: f32,
    pub near: f32,
    pub down: f32,
}

impl Touch {
    /// Follows what happens to a button, a moment behind.
    pub fn of(ui: &Ui, response: &Response, lit: bool) -> Self {
        let follow = |what, on| {
            let id = response.id.with(what);
            ui.ctx().animate_bool_with_time(id, on, FOLLOW)
        };
        Self {
            lit: follow("lit", lit),
            near: follow("near", response.hovered() || response.has_focus()),
            down: follow("down", response.is_pointer_button_down_on()),
        }
    }

    /// The color of what is written on the button.
    pub fn ink(self) -> Color32 {
        let rest = TEXT.lerp_to_gamma(GLASS, 0.7 * self.near);
        rest.lerp_to_gamma(INK, self.lit)
    }
}

/// A button of dark glass with a lamp behind it, which shines `halo` far. The lamp glows under
/// the pointer, and the button sinks while it is pressed.
pub fn button_shape(place: Rect, touch: Touch, halo: f32) -> Shape {
    let radius = place.height() / 2.0;
    let Touch { lit, near, down } = touch;
    let (raised, light) = (1.0 - down, lit.max(0.5 * near));
    let glass = |n: usize| REST[n].lerp_to_gamma(LIT[n], lit);
    Shape::Vec(vec![
        fading(place, radius, 10.0, |faces| {
            black(raised * (35.0 + 160.0 * from_light(faces)))
        }),
        glow(place, radius, halo, GOLD.gamma_multiply(0.6 * light)),
        filled(place, radius, [glass(0), glass(1)]),
        fading(place, radius, -8.0, |faces| {
            black(down * (30.0 + 190.0 * to_light(faces)))
        }),
        rim(place, radius, 1.0 + 0.6 * lit, |faces| {
            let rest = white(24.0 + 40.0 * raised * to_light(faces));
            rest.lerp_to_gamma(GLASS, light)
        }),
    ])
}

/// A small light that tells a state.
pub fn led_shape(center: Pos2, color: Color32) -> Shape {
    let place = Rect::from_center_size(center, Vec2::splat(8.0));
    let bulb = CircleShape::filled(center, 4.0, color);
    Shape::Vec(vec![
        glow(place, 4.0, 7.0, color.gamma_multiply(0.6)),
        bulb.into(),
    ])
}

/// Adds one to a line.
pub fn led(ui: &mut Ui, color: Color32) -> Response {
    let (place, response) = ui.allocate_exact_size(vec2(10.0, 16.0), Sense::hover());
    ui.painter().add(led_shape(place.center(), color));
    response
}

/// One line of an exact height, so everything keeps its place whatever the fonts on this computer.
pub fn line<R>(ui: &mut Ui, height: f32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let size = vec2(ui.available_width(), height);
    let (place, _) = ui.allocate_exact_size(size, Sense::hover());
    let inside = UiBuilder::new()
        .max_rect(place)
        .layout(Layout::left_to_right(Align::Center));
    contents(&mut ui.new_child(inside))
}

/// Text right on a cover. Its shadow keeps it readable over any part of the picture.
pub fn text(ui: &mut Ui, text: RichText) -> Response {
    let label = Label::new(text).truncate().selectable(false);
    let (at, galley, response) = label.layout_in_ui(ui);
    for way in [vec2(0.0, 1.0), vec2(1.0, 1.5), vec2(-1.0, 1.0)] {
        ui.painter()
            .galley_with_override_text_color(at + way, galley.clone(), SHADE);
    }
    ui.painter().galley(at, galley, TEXT);
    response
}

/// One cover at an exact place. Nothing on it can push the rest of the page around.
pub fn cover<R>(
    ui: &mut Ui,
    place: Rect,
    name: &str,
    margin: Vec2,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    if stage(ui.ctx(), |stage| stage.stand(place, ui.clip_rect())) {
        ui.painter().add(cover_shape(place));
    }
    // Two covers without a name of their own would mix up what they remember.
    let inside = UiBuilder::new()
        .id_salt(name)
        .max_rect(place.shrink2(margin));
    let mut inside = ui.new_child(inside);
    inside.spacing_mut().item_spacing.y = 0.0;
    contents(&mut inside)
}

/// One cover as large as what is on it.
pub fn cover_around<R>(ui: &mut Ui, margin: Margin, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let under = ui.painter().add(Shape::Noop);
    let shown = Frame::NONE.inner_margin(margin).show(ui, contents);
    let place = shown.response.rect;
    if stage(ui.ctx(), |stage| stage.stand(place, ui.clip_rect())) {
        ui.painter().set(under, cover_shape(place));
    }
    shown.inner
}

/// Sinks what is left of a cover, for figures.
pub fn well<R>(ui: &mut Ui, margin: Vec2, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let place = ui.available_rect_before_wrap();
    ui.painter().add(well_shape(place, WELL));
    let inside = UiBuilder::new().max_rect(place.shrink2(margin));
    let shown = contents(&mut ui.new_child(inside));
    ui.advance_cursor_after_rect(place);
    shown
}

/// A well as large as what is in it.
pub fn well_around<R>(ui: &mut Ui, margin: Margin, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let under = ui.painter().add(Shape::Noop);
    let shown = Frame::NONE.inner_margin(margin).show(ui, contents);
    let shape = well_shape(shown.response.rect, 15.0);
    ui.painter().set(under, shape);
    shown.inner
}

/// A sunken pill around a few figures in a line.
pub fn chip<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    const HEIGHT: f32 = 30.0;
    const BESIDE: f32 = 12.0;
    let under = ui.painter().add(Shape::Noop);
    let corner = pos2(ui.cursor().left(), ui.max_rect().center().y - HEIGHT / 2.0);
    let place = Rect::from_min_size(corner, vec2(ui.available_width(), HEIGHT));
    let inside = UiBuilder::new()
        .max_rect(place.shrink2(vec2(BESIDE, 0.0)))
        .layout(Layout::left_to_right(Align::Center));
    let mut inside = ui.new_child(inside);
    let shown = contents(&mut inside);
    let place = place.with_max_x(inside.min_rect().right() + BESIDE);
    ui.painter().set(under, well_shape(place, HEIGHT / 2.0));
    ui.advance_cursor_after_rect(place);
    shown
}

/// Which covers a page has, for the change to another page.
#[derive(Clone, Default)]
pub struct Stage {
    /// They are moving, so the pages only tell where theirs belong.
    pub moving: bool,
    pub covers: Vec<Rect>,
}

impl Stage {
    /// Notes down a cover, as far as it can be seen. True when it has to be painted as well.
    fn stand(&mut self, place: Rect, seen: Rect) -> bool {
        let seen = place.intersect(seen);
        if seen.is_positive() {
            self.covers.push(seen);
        }
        !self.moving
    }
}

pub fn stage<R>(ctx: &Context, change: impl FnOnce(&mut Stage) -> R) -> R {
    ctx.data_mut(|data| change(data.get_temp_mut_or_default(Id::unique("soft-stage"))))
}

/// What a button has in front of its text.
#[derive(Clone, Copy)]
enum Sign {
    Led(Color32),
    Coin,
    Picture(SizedTexture),
}

/// A button with a lamp in it, lit while it is chosen.
pub struct Lamp {
    text: WidgetText,
    sign: Option<Sign>,
    lit: bool,
    size: Vec2,
}

impl Lamp {
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self {
            text: text.into(),
            sign: None,
            lit: false,
            size: Vec2::ZERO,
        }
    }

    /// Shows a picture, and its name beside the pointer.
    pub fn picture(name: &str, picture: SizedTexture) -> Self {
        Self {
            sign: Some(Sign::Picture(picture)),
            ..Self::new(name)
        }
    }

    pub fn led(mut self, color: Color32) -> Self {
        self.sign = Some(Sign::Led(color));
        self
    }

    /// An old coin with a square hole.
    pub fn coin(mut self) -> Self {
        self.sign = Some(Sign::Coin);
        self
    }

    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    pub fn min_size(mut self, size: Vec2) -> Self {
        self.size = size;
        self
    }
}

/// How much room each of them takes, with the space before the text.
const LED: f32 = 16.0;
const COIN: f32 = 21.0;
const PICTURE: f32 = 22.0;

/// A button that has its place in the layout but is not painted yet.
struct Laid {
    text: Arc<Galley>,
    sign: Option<Sign>,
    /// How much room the sign and the text take.
    width: f32,
    response: Response,
}

impl Lamp {
    fn laid(self, ui: &mut Ui) -> Laid {
        let padding = ui.spacing().button_padding;
        let sign = match self.sign {
            Some(Sign::Led(_)) => LED,
            Some(Sign::Coin) => COIN,
            Some(Sign::Picture(_)) => PICTURE,
            None => 0.0,
        };
        let room = (ui.available_width() - 2.0 * padding.x - sign).max(0.0);
        let text = self
            .text
            .into_galley(ui, Some(TextWrapMode::Truncate), room, TextStyle::Button);
        let width = match self.sign {
            Some(Sign::Picture(_)) => sign,
            _ => sign + text.size().x,
        };
        let size = vec2(width, text.size().y) + 2.0 * padding;
        let (_, response) = ui.allocate_at_least(size.max(self.size), Sense::click());
        let (name, enabled) = (text.text().to_owned(), ui.is_enabled());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &name));
        Laid {
            text,
            sign: self.sign,
            width,
            response: response.on_hover_cursor(CursorIcon::PointingHand),
        }
    }
}

impl Laid {
    fn write(self, ui: &Ui, touch: Touch) -> Response {
        let painter = ui.painter();
        let middle = self.response.rect.center() + vec2(0.0, touch.down);
        let left = middle.x - self.width / 2.0;
        let mut start = left;
        match self.sign {
            Some(Sign::Led(color)) => {
                painter.add(led_shape(pos2(left + 4.0, middle.y), color));
                start += LED;
            }
            Some(Sign::Coin) => {
                let coin = pos2(left + 7.0, middle.y);
                let hole = Rect::from_center_size(coin, Vec2::splat(4.6));
                let stroke = Stroke::new(1.4, touch.ink());
                painter.add(Shape::line(arc(coin, 6.4, 0.0, TAU), stroke));
                painter.rect_stroke(hole, 0.6, stroke, StrokeKind::Middle);
                start += COIN;
            }
            Some(Sign::Picture(picture)) => {
                let place = Rect::from_center_size(middle, Vec2::splat(PICTURE));
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(picture.id, place, whole, Color32::WHITE);
                return self.response.on_hover_text(self.text.text());
            }
            None => {}
        }
        let top = middle.y - self.text.size().y / 2.0;
        let at = pos2(start.round(), top.round());
        painter.galley_with_override_text_color(at, self.text, touch.ink());
        self.response
    }
}

impl Widget for Lamp {
    fn ui(self, ui: &mut Ui) -> Response {
        let lit = self.lit;
        let laid = self.laid(ui);
        let place = laid.response.rect;
        if !ui.is_rect_visible(place) {
            return laid.response;
        }
        let touch = Touch::of(ui, &laid.response, lit);
        ui.painter().add(button_shape(place, touch, 15.0));
        laid.write(ui, touch)
    }
}

/// Buttons of which one is lit. Returns the one the player wants, to which the light slides over.
pub fn choose<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    chosen: T,
    buttons: impl IntoIterator<Item = (T, Lamp)>,
) -> T {
    let laid: Vec<_> = buttons
        .into_iter()
        .map(|(value, lamp)| (value, lamp.laid(ui)))
        .collect();
    let place = |n: usize| laid[n].1.response.rect;
    let goal = laid.iter().position(|(value, _)| *value == chosen);
    let light = goal.map(|goal| {
        let id = ui.scope_id().with(name);
        let at = ui.ctx().animate_value_with_time(id, goal as f32, SLIDE);
        let (before, after) = (place(at.floor() as usize), place(at.ceil() as usize));
        if goal as f32 > at {
            slid(before, after, at.fract())
        } else {
            slid(after, before, 1.0 - at.fract())
        }
    });
    let touch = |ui: &Ui, laid: &Laid| {
        let place = laid.response.rect;
        let covered = light.map_or(0.0, |light| light.intersect(place).area().max(0.0));
        Touch {
            lit: (covered / place.area()).clamp(0.0, 1.0),
            ..Touch::of(ui, &laid.response, false)
        }
    };
    for (_, laid) in &laid {
        let rest = Touch {
            lit: 0.0,
            ..touch(ui, laid)
        };
        ui.painter()
            .add(button_shape(laid.response.rect, rest, 15.0));
    }
    if let Some(light) = light {
        let lit = Touch {
            lit: 1.0,
            near: 0.0,
            down: 0.0,
        };
        ui.painter().add(button_shape(light, lit, 15.0));
    }
    let mut wanted = chosen;
    for (value, laid) in laid {
        let touch = touch(ui, &laid);
        if laid.write(ui, touch).clicked() {
            wanted = value;
        }
    }
    wanted
}

/// Where the light is on its way. Its front runs ahead of its back, so it stretches and catches
/// up with itself.
fn slid(from: Rect, to: Rect, way: f32) -> Rect {
    let (front, back) = (easing::cubic_out(way), easing::cubic_in(way));
    let span = |from: Rangef, to: Rangef| {
        let (low, high) = if to.center() > from.center() {
            (back, front)
        } else {
            (front, back)
        };
        Rangef::new(lerp(from.min..=to.min, low), lerp(from.max..=to.max, high))
    };
    Rect::from_x_y_ranges(
        span(from.x_range(), to.x_range()),
        span(from.y_range(), to.y_range()),
    )
}

/// A sunken place to type in. Its rim glows while it has the keyboard.
pub fn field(ui: &mut Ui, size: Vec2, margin: Margin, edit: TextEdit) -> Response {
    let (place, _) = ui.allocate_exact_size(size, Sense::hover());
    let under = ui.painter().add(Shape::Noop);
    let edit = edit
        .frame(Frame::NONE.inner_margin(margin))
        .desired_width(size.x)
        .min_size(size);
    let response = ui.put(place, edit);
    let typing =
        ui.ctx()
            .animate_bool_with_time(response.id.with("typing"), response.has_focus(), FOLLOW);
    let radius = size.y / 2.0;
    let shape = Shape::Vec(vec![
        glow(place, radius, 12.0, GOLD.gamma_multiply(0.45 * typing)),
        well_shape(place, radius),
        rim(place, radius, 1.0, |_| GLASS.gamma_multiply(0.8 * typing)),
    ]);
    ui.painter().set(under, shape);
    response
}

/// A small sunken box that lights up while it is ticked.
pub fn tick(ui: &mut Ui, ticked: &mut bool, label: &str) -> Response {
    const BOX: f32 = 20.0;
    let font = TextStyle::Body.resolve(ui.style());
    let label = ui.painter().layout_no_wrap(label.to_owned(), font, TEXT);
    let size = vec2(BOX + 10.0 + label.size().x, BOX.max(label.size().y));
    let (place, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *ticked = !*ticked;
        response.mark_changed();
    }
    let (name, on, enabled) = (label.text().to_owned(), *ticked, ui.is_enabled());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, &name));
    let touch = Touch::of(ui, &response, on);
    let middle = place.left_center() + vec2(BOX / 2.0, 0.0);
    let square = Rect::from_center_size(middle, Vec2::splat(BOX));
    let light = touch.lit.max(0.5 * touch.near);
    let painter = ui.painter();
    painter.add(Shape::Vec(vec![
        glow(square, 6.0, 10.0, GOLD.gamma_multiply(0.6 * light)),
        well_shape(square, 6.0),
        filled(
            square,
            6.0,
            LIT.map(|glass| glass.gamma_multiply(touch.lit)),
        ),
        rim(square, 6.0, 1.0, |_| GLASS.gamma_multiply(light)),
    ]));
    let mark = [vec2(-4.5, 0.5), vec2(-1.3, 3.8), vec2(5.0, -3.6)].map(|way| middle + way);
    let ink = INK.gamma_multiply(touch.lit);
    painter.add(Shape::line(mark.to_vec(), Stroke::new(2.4, ink)));
    let at = pos2(
        square.right() + 10.0,
        place.center().y - label.size().y / 2.0,
    );
    painter.galley(at, label, TEXT);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// How far something has come: a sunken track that fills with light.
pub fn track(ui: &mut Ui, size: Vec2, way: f32, color: Color32, text: String) -> Response {
    let (place, response) = ui.allocate_exact_size(size, Sense::hover());
    let radius = size.y / 2.0;
    let painter = ui.painter();
    painter.add(well_shape(place, radius));
    if way > 0.0 {
        let width = (size.x * way.min(1.0)).max(size.y);
        let light = place.with_max_x(place.left() + width).shrink(2.0);
        painter.add(glow(light, radius, 9.0, color.gamma_multiply(0.5)));
        let top = color.lerp_to_gamma(Color32::WHITE, 0.25);
        painter.add(filled(light, radius - 2.0, [top, color]));
    }
    let font = TextStyle::Small.resolve(ui.style());
    let text = painter.layout_no_wrap(text, font, Color32::WHITE);
    painter.galley(place.center() - text.size() / 2.0, text, Color32::WHITE);
    response
}

/// The picture behind everything, blurred, and which part of the window it fills.
#[derive(Clone, Copy)]
pub struct Frost {
    pub picture: TextureId,
    pub window: Rect,
    /// The part of the picture that is shown there.
    pub shown: Rect,
}

impl Frost {
    pub fn remember(self, ctx: &Context) {
        ctx.data_mut(|data| data.insert_temp(Id::unique("soft-frost"), self));
    }

    fn part(&self, place: Rect) -> Rect {
        let within = |pos: Pos2| {
            let way = (pos - self.window.min) / self.window.size();
            self.shown.min + way * self.shown.size()
        };
        Rect::from_min_max(within(place.min), within(place.max))
    }
}

/// A cover in front of a whole page: frosted, so that nothing behind it disturbs the text.
pub fn dialog<R>(ui: &mut Ui, margin: f32, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let under = ui.painter().add(Shape::Noop);
    let shown = Frame::NONE.inner_margin(margin).show(ui, contents);
    let place = shown.response.rect;
    let frost = ui
        .ctx()
        .data(|data| data.get_temp::<Frost>(Id::unique("soft-frost")));
    let behind = match frost {
        Some(frost) => RectShape::filled(place, COVER, Color32::from_gray(120))
            .with_texture(frost.picture, frost.part(place)),
        None => RectShape::filled(place, COVER, crate::appearance::BACKGROUND),
    };
    let shape = Shape::Vec(vec![
        fading(place, COVER, 34.0, |_| black(190.0)),
        behind.into(),
        cover_shape(place),
    ]);
    ui.painter().set(under, shape);
    shown.inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Modifiers, PointerButton, RawInput};

    fn frame(ctx: &Context, events: Vec<Event>, mut page: impl FnMut(&mut Ui)) {
        let input = RawInput {
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| page(ui));
        output.textures_delta.clear();
    }

    fn click(ctx: &Context, pos: Pos2, mut page: impl FnMut(&mut Ui)) {
        for pressed in [true, false] {
            let press = Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(ctx, vec![Event::PointerMoved(pos), press], &mut page);
        }
    }

    /// The color in the very middle of what a shape fills.
    fn middle(shape: &Shape, place: Rect) -> Color32 {
        match shape {
            Shape::Vec(shapes) => {
                let colors = shapes.iter().map(|shape| middle(shape, place));
                colors.fold(Color32::TRANSPARENT, |below, color| below.blend(color))
            }
            Shape::Mesh(mesh) => {
                let mut points = mesh.vertices.iter();
                let there = points.find(|point| point.pos == place.center());
                there.map_or(Color32::TRANSPARENT, |point| point.color)
            }
            _ => Color32::TRANSPARENT,
        }
    }

    #[test]
    fn a_cover_lets_the_picture_through_and_a_well_is_dark_enough_to_read_on() {
        let place = Rect::from_min_size(pos2(50.0, 50.0), vec2(300.0, 200.0));
        let cover = middle(&cover_shape(place), place);
        assert!(cover.a() > 0 && cover.a() < 26, "{cover:?}");
        let well = middle(&well_shape(place, WELL), place);
        assert!(
            well.a() > 100 && [well.r(), well.g(), well.b()] == [0; 3],
            "{well:?}"
        );
    }

    #[test]
    fn on_the_move_a_page_only_tells_where_its_covers_belong() {
        let place = Rect::from_min_size(pos2(50.0, 50.0), vec2(300.0, 200.0));
        for moving in [false, true] {
            let ctx = Context::default();
            stage(&ctx, |stage| stage.moving = moving);
            let mut output = ctx.run_ui(RawInput::default(), |ui| {
                cover(ui, place, "one", Vec2::ZERO, |_| {});
            });
            output.textures_delta.clear();
            assert_eq!(output.shapes.is_empty(), moving);
            assert_eq!(stage(&ctx, |stage| stage.covers.clone()), [place]);
        }
    }

    #[test]
    fn a_lamp_can_be_pressed_unless_it_is_disabled() {
        for enabled in [true, false] {
            let ctx = Context::default();
            let mut clicks = 0;
            let mut page = |ui: &mut Ui| {
                let button = Lamp::new("Press").min_size(vec2(80.0, 30.0));
                clicks += usize::from(ui.add_enabled(enabled, button).clicked());
            };
            frame(&ctx, vec![], &mut page);
            click(&ctx, pos2(40.0, 15.0), &mut page);
            assert_eq!(clicks, usize::from(enabled));
        }
    }

    #[test]
    fn one_of_several_buttons_is_chosen_at_a_time() {
        let ctx = Context::default();
        let mut chosen = "a";
        let mut page = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let button = |name| (name, Lamp::new(name).min_size(vec2(80.0, 30.0)));
            chosen = choose(ui, "letters", chosen, ["a", "b", "c"].map(button));
        };
        frame(&ctx, vec![], &mut page);
        click(&ctx, pos2(40.0, 75.0), &mut page);
        assert_eq!(chosen, "c");
    }

    #[test]
    fn the_light_stretches_on_its_way_and_fits_at_both_ends() {
        let left = Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 30.0));
        let right = left.translate(vec2(110.0, 0.0));
        for (from, to) in [(left, right), (right, left)] {
            assert_eq!((slid(from, to, 0.0), slid(from, to, 1.0)), (from, to));
            let half = slid(from, to, 0.5);
            assert!(half.width() > 150.0 && from.union(to).contains_rect(half));
            assert_eq!(half.y_range(), from.y_range());
        }
    }

    #[test]
    fn a_click_on_the_label_ticks_the_box_and_another_clears_it() {
        let ctx = Context::default();
        let mut ticked = false;
        frame(&ctx, vec![], |ui| {
            tick(ui, &mut ticked, "I understand");
        });
        for expected in [true, false] {
            click(&ctx, pos2(60.0, 10.0), |ui| {
                tick(ui, &mut ticked, "I understand");
            });
            assert_eq!(ticked, expected);
        }
    }
}
