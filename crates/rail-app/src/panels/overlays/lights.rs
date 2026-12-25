//! The layer over the map: the lights that call for the signaller, and the tooltips.

use std::{sync::Arc, time::Duration};

use gpui_kit::{
    assets::{IconName, icon_assets},
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::*,
    *,
};
use rail_session::{
    attention_lights::{
        AttentionLight, FlashButton, LightColour, attention_lights, flash_button, lights_pulse,
    },
    session::Session,
};

use crate::{
    map_view::{Hover, MapEvent, MapView},
    settings::Toggle,
    shell::AppModel,
};

icon_assets!(
    pub LightIcons,
    [
        Flame,
        TrainFront,
        Siren,
        Wrench,
        PhoneCall,
        Construction,
        TriangleAlert,
        Bell,
        BellOff,
    ]
);

/// why: the icon set has no railway signal.
const SIGNAL_ICON: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="7" y="2" width="10" height="16" rx="5"/><circle cx="12" cy="7" r="1.5"/><circle cx="12" cy="13" r="1.5"/><path d="M12 18v4M9 22h6"/></svg>"#;

/// Four frames a second, which is all a slow pulse needs.
const FRAME: Duration = Duration::from_millis(250);
/// One pulse, two seconds long.
const PULSE: [f32; 8] = [1.0, 0.9, 0.75, 0.6, 0.5, 0.6, 0.75, 0.9];

/// Lights and tooltips, in a layer as large as the map. Its parent takes no
/// clicks, so only what is drawn here should occlude the map.
pub struct Layer {
    pub(super) session: Entity<Session>,
    pub(super) map: Entity<MapView>,
    pub(super) app: Entity<AppModel>,
    /// What the map last said is under the pointer.
    pub(super) hover: Option<Hover>,
    /// Where the pointer is now, which the tooltips follow.
    pub(super) pointer: Point<Pixels>,
    /// The frame of the pulse, and what moves it on while the lights flash.
    frame: usize,
    flashing: Option<Task<()>>,
}

impl Layer {
    pub fn new(
        session: Entity<Session>,
        map: Entity<MapView>,
        app: Entity<AppModel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&session, |this, _, cx| {
            this.sync_flashing(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&app, |this, _, cx| {
            this.sync_flashing(cx);
            cx.notify();
        })
        .detach();
        cx.subscribe(&map, |this, _, event, cx| {
            if let MapEvent::Hovered(hover) = event {
                this.hover = *hover;
                if let Some(hover) = hover {
                    this.pointer = hover.position;
                }
                cx.notify();
            }
        })
        .detach();
        let mut layer = Self {
            session,
            map,
            app,
            hover: None,
            pointer: Point::default(),
            frame: 0,
            flashing: None,
        };
        layer.sync_flashing(cx);
        layer
    }

    /// Whether a frame of the pulse is asked for again and again.
    pub fn flashing(&self) -> bool {
        self.flashing.is_some()
    }

    fn sync_flashing(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let run = session.view.as_ref().map(|view| view.run);
        let pulse = lights_pulse(self.app.read(cx).settings().flash_warnings, run)
            && !attention_lights(session.view.as_deref()).is_empty()
            && !cx.reduce_motion();
        if !pulse {
            self.flashing = None;
            self.frame = 0;
        } else if self.flashing.is_none() {
            self.flashing = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(FRAME).await;
                    let went = this.update(cx, |this, cx| {
                        this.frame = (this.frame + 1) % PULSE.len();
                        cx.notify();
                    });
                    // why: fails only once the layer has gone.
                    if went.is_err() {
                        break;
                    }
                }
            }));
        }
    }

    fn lights(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let lit = attention_lights(self.session.read(cx).view.as_deref());
        if lit.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let dark = theme.is_dark();
        let opacity = PULSE.get(self.frame).copied().unwrap_or(1.0);
        let FlashButton {
            label,
            title,
            pressed,
        } = flash_button(self.app.read(cx).settings().flash_warnings);
        let lights = lit.into_iter().map(|light| {
            let hint = light.hint();
            div()
                .id(light.label())
                .role(Role::Image)
                .aria_label(light.label())
                .p_1()
                .opacity(opacity)
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(hint).build(window, cx)
                })
                .child(icon(light_icon(light), colour(light.colour(), dark), 20.))
                .test_support()
        });
        let bell = if pressed {
            IconName::Bell
        } else {
            IconName::BellOff
        };
        let toggle = Button::new("flash-lights")
            .ghost()
            .xsmall()
            .accessibility_label(label)
            .tooltip(title)
            .child(icon(source(bell), hex(theme.foreground), 14.))
            .on_click(cx.listener(|this, _, _, cx| {
                this.app.update(cx, |app, cx| {
                    app.change_settings(|settings| settings.flip(Toggle::FlashWarnings), cx);
                });
            }));
        Some(
            div()
                .id("attention-lights")
                .absolute()
                .left_4()
                .top_16()
                .occlude()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .p_1()
                .rounded_xl()
                .border_1()
                .border_color(theme.border)
                .bg(theme.background.opacity(0.9))
                .shadow_sm()
                .children(lights)
                .child(toggle)
                .test_support()
                .into_any_element(),
        )
    }
}

fn source(name: IconName) -> String {
    let path = gpui_kit::component::IconNamed::path(name);
    // why: the set above holds every icon asked for, and a missing one only leaves its place empty.
    LightIcons
        .load(&path)
        .ok()
        .flatten()
        .and_then(|bytes| String::from_utf8(bytes.into_owned()).ok())
        .unwrap_or_default()
}

fn light_icon(light: AttentionLight) -> String {
    match light {
        AttentionLight::Crash => source(IconName::Flame),
        AttentionLight::Derail => source(IconName::TrainFront),
        AttentionLight::Spad => source(IconName::Siren),
        AttentionLight::Failed => source(IconName::Wrench),
        AttentionLight::CallOn => source(IconName::PhoneCall),
        AttentionLight::SignalStop => SIGNAL_ICON.to_owned(),
        AttentionLight::Buffers => source(IconName::Construction),
        AttentionLight::Crossing => source(IconName::TriangleAlert),
    }
}

/// The web app's colours, a step brighter on a dark ground.
fn colour(colour: LightColour, dark: bool) -> u32 {
    let (light, bright) = match colour {
        LightColour::Red => (0xe7000b, 0xff6467),
        LightColour::Yellow => (0xd08700, 0xfdc700),
        LightColour::Orange => (0xf54900, 0xff8904),
        LightColour::Fuchsia => (0xc800de, 0xed6aff),
        LightColour::Green => (0x00a63e, 0x05df72),
        LightColour::Cyan => (0x0092b8, 0x00d3f2),
        LightColour::Amber => (0xe17100, 0xffb900),
    };
    if dark { bright } else { light }
}

fn hex(colour: Hsla) -> u32 {
    u32::from(Rgba::from(colour)) >> 8
}

fn icon(svg: String, colour: u32, size: f32) -> Img {
    let svg = svg.replace("currentColor", &format!("#{colour:06x}"));
    img(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        svg.into_bytes(),
    )))
    .size(px(size))
}

impl Render for Layer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layer = cx.entity();
        // why: a canvas hears the pointer move without taking the mouse from the map.
        let follow = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        layer.update(cx, |this, cx| this.follow(event.position, cx));
                    }
                });
            },
        )
        .absolute()
        .size_full();
        div()
            .size_full()
            .relative()
            .child(follow)
            .children(self.lights(cx))
            .children(self.tooltips(cx))
    }
}
