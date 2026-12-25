//! The list of pieces to place, with their pictures, and the choice of a signal's aspect.

use std::{
    collections::BTreeMap,
    rc::Rc,
    sync::{Arc, OnceLock},
};

use gpui_kit::{
    component::{
        ActiveTheme as _, IconName, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use image::{Frame, RgbaImage};
use rail_core::{
    enums::{ParapetType, Platform},
    track::{SignalAspect, Subtype, TrackKind, aspect_to_label, subtype_with_aspect},
};
use rail_editor::pieces::{Piece, PieceKind};
use smallvec::smallvec;

use crate::{
    art::{ArtId, ArtLibrary, Palette, Rgb, signal_track_lie},
    piece_art::PieceArt,
};

/// The side of a piece's picture and of an aspect's, in points.
const TRACK_PREVIEW: f32 = 28.0;
const ASPECT_PREVIEW: f32 = 24.0;
const TILE: f32 = 36.0;

/// why: display order is a palette concern, while the wording is shared with tooltips and undo labels.
const TRACK_KINDS: [TrackKind; 11] = [
    TrackKind::Straight,
    TrackKind::Curved,
    TrackKind::Switch,
    TrackKind::Signal,
    TrackKind::Buffer,
    TrackKind::Exit,
    TrackKind::Directed,
    TrackKind::Crossover,
    TrackKind::Flyover,
    TrackKind::Linked,
    TrackKind::BridgeUnderpass,
];

const ELEMENT_KINDS: [PieceKind; 5] = [
    PieceKind::NamedLocation,
    PieceKind::Concourse,
    PieceKind::Parapet,
    PieceKind::Platform,
    PieceKind::LevelCrossing,
];

const ASPECTS: [SignalAspect; 4] = [
    SignalAspect::FourAspect,
    SignalAspect::ThreeAspect,
    SignalAspect::TwoAspect,
    SignalAspect::Shunt,
];

pub fn kind_label(kind: PieceKind) -> &'static str {
    match kind {
        PieceKind::Track(kind) => kind.short_label(),
        PieceKind::NamedLocation => "Named Location",
        PieceKind::Concourse => "Concourse",
        PieceKind::Parapet => "Parapet",
        PieceKind::Platform => "Platform",
        PieceKind::LevelCrossing => "Level Crossing",
    }
}

/// The pieces of one heading, as the list shows them.
pub fn pieces_of(kind: PieceKind, aspect: SignalAspect) -> Vec<Piece> {
    match kind {
        PieceKind::Track(kind) => Subtype::of_kind(kind)
            .into_iter()
            .map(|subtype| Piece::Track(subtype, aspect))
            .collect(),
        PieceKind::NamedLocation => vec![Piece::NamedLocation],
        PieceKind::Concourse => vec![Piece::Concourse],
        PieceKind::Parapet => ParapetType::ALL
            .iter()
            .map(|&parapet| Piece::Parapet(parapet))
            .collect(),
        PieceKind::Platform => Platform::ALL
            .iter()
            .map(|&side| Piece::Platform(side))
            .collect(),
        PieceKind::LevelCrossing => vec![Piece::LevelCrossing],
    }
}

/// The piece's name as the map file spells it, with a signal's aspect.
pub fn piece_name(piece: Piece) -> String {
    match piece {
        Piece::Track(subtype, aspect) => {
            let aspect = (subtype.kind() == TrackKind::Signal).then_some(aspect.value());
            subtype_with_aspect(subtype.as_str(), aspect)
        }
        Piece::NamedLocation => "NAMEDLOCATION_SET".to_owned(),
        Piece::Concourse => "CONCOURSE_SET".to_owned(),
        Piece::Parapet(parapet) => parapet.as_str().to_owned(),
        Piece::Platform(side) => format!("PLATFORM_{}_SET", side.as_str()),
        Piece::LevelCrossing => "LEVELCROSSING".to_owned(),
    }
}

struct Art {
    library: ArtLibrary,
    pieces: PieceArt,
}

/// why: the art is built into the app, so it can only fail to load if the build is broken,
/// which the map's own loading reports.
fn art() -> Option<&'static Art> {
    static ART: OnceLock<Option<Art>> = OnceLock::new();
    ART.get_or_init(|| {
        let library = ArtLibrary::load().ok()?;
        let pieces = PieceArt::new(&library).ok()?;
        Some(Art { library, pieces })
    })
    .as_ref()
}

/// The art file a piece's picture is drawn from.
#[cfg(test)]
fn preview_file(piece: Piece) -> Option<&'static str> {
    let art = art()?;
    art.library.name(art.pieces.ghost(piece)?)
}

/// What a baked picture depends on.
type Key = (ArtId, u32, [u8; 3], [u8; 3], bool);

/// why: an image made anew each frame would be uploaded to the graphics card each frame.
#[derive(Default)]
struct Previews(BTreeMap<Key, Arc<RenderImage>>);

impl Global for Previews {}

fn rgb_of(colour: Hsla) -> [u8; 3] {
    let colour = Rgba::from(colour);
    let byte = |channel: f32| (channel.clamp(0., 1.) * 255. + 0.5) as u8;
    [byte(colour.r), byte(colour.g), byte(colour.b)]
}

/// One art file drawn `side` points square in the theme's colours.
fn picture(
    id: ArtId,
    side: f32,
    flip_signals: bool,
    window: &Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let art = art()?;
    let device = (side * window.scale_factor()).clamp(1.0, 512.0) as u32;
    let rail = rgb_of(cx.theme().foreground);
    let platform = rgb_of(cx.theme().muted_foreground);
    let key = (id, device, rail, platform, flip_signals);
    let cached = cx.default_global::<Previews>().0.get(&key).cloned();
    let image = match cached {
        Some(image) => image,
        None => {
            let sprite = art.library.sprite(id)?;
            let lie = art
                .library
                .name(id)
                .filter(|_| flip_signals)
                .and_then(signal_track_lie);
            let [r, g, b] = rail;
            let [pr, pg, pb] = platform;
            let palette = Palette {
                rail: Rgb(r, g, b),
                platform: Rgb(pr, pg, pb),
            };
            let pixels = match lie {
                Some(lie) => sprite.flipped(lie).bake(device, device, palette),
                None => sprite.bake(device, device, palette),
            };
            let buffer = RgbaImage::from_raw(device, device, pixels)?;
            let image = Arc::new(RenderImage::new(smallvec![Frame::new(buffer)]));
            cx.default_global::<Previews>().0.insert(key, image.clone());
            image
        }
    };
    Some(
        img(ImageSource::Render(image))
            .size(px(side))
            .into_any_element(),
    )
}

/// A piece's picture, on the side of the track that signals are set to stand.
#[derive(IntoElement)]
pub struct TrackPreview {
    piece: Piece,
    signals_on_right: bool,
}

impl TrackPreview {
    pub fn new(piece: Piece, signals_on_right: bool) -> Self {
        Self {
            piece,
            signals_on_right,
        }
    }
}

impl RenderOnce for TrackPreview {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = art().and_then(|art| art.pieces.ghost(self.piece));
        let image = id.and_then(|id| picture(id, TRACK_PREVIEW, self.signals_on_right, window, cx));
        div().flex_none().size(px(TRACK_PREVIEW)).children(image)
    }
}

/// The picture of an aspect, which has a number and so keeps its side.
#[derive(IntoElement)]
pub struct AspectPreview(pub SignalAspect);

impl RenderOnce for AspectPreview {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let file = match self.0 {
            SignalAspect::FourAspect => "aspect4.svg",
            SignalAspect::ThreeAspect => "aspect3.svg",
            SignalAspect::TwoAspect => "aspect2.svg",
            SignalAspect::Shunt => "aspectShunt.svg",
        };
        let id = art().and_then(|art| art.library.id(file).ok());
        let image = id.and_then(|id| picture(id, ASPECT_PREVIEW, false, window, cx));
        div().flex_none().size(px(ASPECT_PREVIEW)).children(image)
    }
}

type OnAspect = Rc<dyn Fn(SignalAspect, &mut Window, &mut App)>;

/// The four kinds of signal, with the ids `aspect-4`, `aspect-3`, `aspect-2` and `aspect-1`.
#[derive(IntoElement)]
pub struct AspectPicker {
    selected: Option<SignalAspect>,
    on_change: OnAspect,
}

impl AspectPicker {
    pub fn new(
        selected: Option<SignalAspect>,
        on_change: impl Fn(SignalAspect, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            selected,
            on_change: Rc::new(on_change),
        }
    }
}

impl RenderOnce for AspectPicker {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let buttons = ASPECTS.map(|aspect| {
            let value = aspect.value();
            let name = aspect_to_label(value);
            let chosen = self.selected == Some(aspect);
            let change = self.on_change.clone();
            tile(SharedString::from(format!("aspect-{value}")), chosen)
                .accessibility_label(name.clone())
                .tooltip(name)
                .child(AspectPreview(aspect))
                .on_click(move |_, window, cx| change(aspect, window, cx))
        });
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .mb_1p5()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child("Signal type"),
            )
            .child(div().flex().flex_wrap().gap_1().children(buttons))
    }
}

fn tile(id: SharedString, chosen: bool) -> Button {
    let button = Button::new(id).size(px(TILE)).p_0();
    let button = if chosen {
        button.secondary()
    } else {
        button.ghost()
    };
    button.selected(chosen).toggled(chosen)
}

/// What the player did with the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PieceAction {
    /// Turn to a heading, or back to the first page.
    Kind(Option<PieceKind>),
    /// why: a heading with one piece is chosen from the first page, so it has not been turned to.
    Piece(Piece),
    Aspect(SignalAspect),
    Close,
}

type OnAction = Rc<dyn Fn(PieceAction, &mut Window, &mut App)>;

/// The ids are `piece-back`, `piece-close`, `kind-{heading}` and `piece-{name}`.
#[derive(IntoElement)]
pub struct PieceList {
    /// What the header says until a heading is chosen.
    title: &'static str,
    kind: Option<PieceKind>,
    selected: Option<Piece>,
    aspect: SignalAspect,
    without: Option<PieceKind>,
    signals_on_right: bool,
    on_action: OnAction,
}

impl PieceList {
    pub fn new(
        title: &'static str,
        kind: Option<PieceKind>,
        aspect: SignalAspect,
        signals_on_right: bool,
        on_action: impl Fn(PieceAction, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            title,
            kind,
            selected: None,
            aspect,
            without: None,
            signals_on_right,
            on_action: Rc::new(on_action),
        }
    }

    pub fn selected(mut self, piece: Option<Piece>) -> Self {
        self.selected = piece;
        self
    }

    /// Leaves a heading off the first page.
    pub fn without(mut self, kind: PieceKind) -> Self {
        self.without = Some(kind);
        self
    }

    fn act(
        &self,
        action: PieceAction,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
        let on_action = self.on_action.clone();
        move |_, window, cx| on_action(action, window, cx)
    }

    fn header(&self) -> impl IntoElement + use<> {
        let back = self.kind.map(|_| {
            Button::new("piece-back")
                .ghost()
                .small()
                .icon(IconName::ArrowLeft)
                .accessibility_label("Back to categories")
                .tooltip("Back to categories")
                .on_click(self.act(PieceAction::Kind(None)))
        });
        let title = self.kind.map_or(self.title, kind_label);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .mb_2()
            .child(div().size_6().flex_none().children(back))
            .child(
                div()
                    .id("piece-title")
                    .aria_label(title)
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(title)
                    .test_support(),
            )
            .child(
                Button::new("piece-close")
                    .ghost()
                    .small()
                    .icon(IconName::Close)
                    .accessibility_label("Close palette")
                    .tooltip("Close palette")
                    .on_click(self.act(PieceAction::Close)),
            )
    }

    fn pieces(&self, kind: PieceKind, cx: &App) -> Div {
        let pieces = pieces_of(kind, self.aspect);
        let single = pieces.len() == 1;
        let tiles = (!single).then(|| {
            let tiles = pieces.into_iter().map(|piece| {
                let name = piece_name(piece);
                let button = tile(
                    SharedString::from(format!("piece-{}", plain_name(piece))),
                    self.selected == Some(piece),
                )
                .accessibility_label(name.clone())
                .tooltip(name)
                .child(TrackPreview::new(piece, self.signals_on_right))
                .on_click(self.act(PieceAction::Piece(piece)));
                div().flex().justify_center().child(button)
            });
            div().grid().grid_cols(3).gap_1().children(tiles)
        });
        let hint = single.then(|| {
            div()
                .id("piece-hint")
                .aria_label("Click on canvas to place.")
                .py_2()
                .text_center()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Click on canvas to place.")
                .test_support()
        });
        let aspects = (kind == PieceKind::Track(TrackKind::Signal)).then(|| {
            let on_action = self.on_action.clone();
            div()
                .flex()
                .flex_col()
                .child(separator(cx))
                .child(AspectPicker::new(
                    Some(self.aspect),
                    move |aspect, window, cx| {
                        on_action(PieceAction::Aspect(aspect), window, cx);
                    },
                ))
        });
        div()
            .flex()
            .flex_col()
            .children(hint)
            .children(tiles)
            .children(aspects)
    }

    fn headings(&self, cx: &App) -> Div {
        let tracks = TRACK_KINDS.map(PieceKind::Track);
        let elements = ELEMENT_KINDS
            .into_iter()
            .filter(|&kind| Some(kind) != self.without);
        div()
            .flex()
            .flex_col()
            .child(self.heading_grid("Tracks", tracks, cx))
            .child(separator(cx))
            .child(self.heading_grid("Elements", elements, cx))
    }

    fn heading_grid(
        &self,
        title: &'static str,
        kinds: impl IntoIterator<Item = PieceKind>,
        cx: &App,
    ) -> Div {
        let buttons = kinds.into_iter().map(|kind| {
            let label = kind_label(kind);
            // why: these have only one piece, which is armed at once.
            let action = match kind {
                PieceKind::NamedLocation => PieceAction::Piece(Piece::NamedLocation),
                PieceKind::Concourse => PieceAction::Piece(Piece::Concourse),
                PieceKind::LevelCrossing => PieceAction::Piece(Piece::LevelCrossing),
                PieceKind::Track(_) | PieceKind::Parapet | PieceKind::Platform => {
                    PieceAction::Kind(Some(kind))
                }
            };
            Button::new(SharedString::from(format!("kind-{label}")))
                .ghost()
                .small()
                .accessibility_label(label)
                .child(div().w_full().whitespace_nowrap().child(label))
                .on_click(self.act(action))
        });
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .mb_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().muted_foreground)
                    .child(title.to_uppercase()),
            )
            .child(div().grid().grid_cols(2).gap_1().children(buttons))
    }
}

/// The part of a piece's name that does not change with the aspect.
fn plain_name(piece: Piece) -> String {
    match piece {
        Piece::Track(subtype, _) => subtype.as_str().to_owned(),
        other => piece_name(other),
    }
}

fn separator(cx: &App) -> Div {
    div().my_2().h(px(1.)).flex_none().bg(cx.theme().border)
}

impl RenderOnce for PieceList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let header = self.header();
        let body = match self.kind {
            Some(kind) => self.pieces(kind, cx),
            None => self.headings(cx),
        };
        div().flex().flex_col().child(header).child(body)
    }
}

#[cfg(test)]
mod tests;
