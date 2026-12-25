//! What railway mode shows over the map. Each part decides by itself whether it has something to show.

mod area_panel;
mod element_panel;
mod label_dialogs;
mod palette;
mod piece_list;
mod section_panel;
mod text_panel;
mod toolbar;
pub(crate) mod value_fields;

use gpui_kit::{prelude::*, *};

use crate::{map_view::MapView, shell::AppModel};

pub struct Builder {
    /// In paint order, each placed by itself over the whole map.
    parts: Vec<AnyView>,
}

impl Builder {
    pub fn new(
        app: Entity<AppModel>,
        map: Entity<MapView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        macro_rules! part {
            ($part:ty) => {
                cx.new(|cx| <$part>::new(app.clone(), map.clone(), window, cx))
                    .into()
            };
        }
        Self {
            parts: vec![
                part!(toolbar::Toolbar),
                part!(palette::Palette),
                part!(area_panel::AreaPanel),
                part!(element_panel::ElementPanel),
                part!(section_panel::SectionPanel),
                part!(text_panel::TextPanel),
                part!(label_dialogs::LabelDialogs),
            ],
        }
    }
}

impl Render for Builder {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .absolute()
            .inset_0()
            .children(self.parts.iter().cloned())
    }
}
