//! Turning a checked railway file into a map, and a map into a file.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::ids::{NamedRef, TextId, TrackId};
use super::pictures::{InvalidPictureError, serialize_pictures};
use super::rail_map::RailMap;
use super::serialized::{
    SERIALIZED_MAP_VERSION, SerializedMap, SerializedNamedElement, SerializedParapet,
    SerializedText, SerializedTrack,
};
use crate::elements::Text;
use crate::error::RailwayError;
use crate::track::TrackKind;
use crate::yaml::{self, YamlError};

/// why: its own type so callers can tell a bad map file from a bug.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct InvalidMapError(pub String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LoadError {
    #[error(transparent)]
    Invalid(#[from] InvalidMapError),
    #[error(transparent)]
    Railway(#[from] RailwayError),
    #[error(transparent)]
    Picture(#[from] InvalidPictureError),
}

impl RailMap {
    /// Reads and loads the text of a railway file.
    pub fn from_yaml(text: &str) -> Result<Self, LoadError> {
        Self::from_serialized(&SerializedMap::parse(text)?)
    }

    pub fn from_serialized(data: &SerializedMap) -> Result<Self, LoadError> {
        let mut map = Self::new();
        map.set_image_size(data.image_size);
        map.set_home(data.home);
        map.add_saved_contents(data, 0, 0)?;
        Ok(map)
    }

    /// why: loading a file and placing a copied area share this, so neither can miss a field the other keeps.
    pub(crate) fn add_saved_contents(
        &mut self,
        data: &SerializedMap,
        dx: i32,
        dy: i32,
    ) -> Result<(), LoadError> {
        // why: each add_track would otherwise drop pairs whose neighbours have not been loaded yet.
        self.deferring_revalidation(|map| {
            let texts: Vec<TextId> = data
                .texts
                .iter()
                .map(|s| {
                    let text = Text::new(
                        s.x + f64::from(dx),
                        s.y + f64::from(dy),
                        s.readable_text.clone(),
                        s.font.clone(),
                    );
                    map.add_text(text)
                })
                .collect();
            let label = |map: &mut Self, element: NamedRef, index: Option<usize>| {
                if let Some(&text) = index.and_then(|i| texts.get(i)) {
                    map.set_name(element, Some(text));
                }
            };
            let shifted = |x: i32, y: i32| (x.saturating_add(dx), y.saturating_add(dy));

            // why: where each linked track says its partner is, in the coordinates of the saved data.
            let mut links: BTreeMap<TrackId, [f64; 2]> = BTreeMap::new();
            for s in &data.tracks {
                let (x, y) = shifted(s.x, s.y);
                let id = map.add_track(s.data, x, y)?;
                map.set_main_speed(id, s.main_speed);
                map.set_main_length(id, s.main_length);
                map.set_secondary_speed(id, s.secondary_speed);
                map.set_secondary_length(id, s.secondary_length);
                // why: the adder drops a pair an older build wrote through an impossible turn or against a one-way track.
                for p in s.preferred_directions.iter().flatten() {
                    if let (Ok(entry), Ok(exit)) = (u8::try_from(p.entry), u8::try_from(p.exit)) {
                        map.add_preferred_direction(id, entry, exit);
                    }
                }
                label(map, NamedRef::Track(id), s.text_index);
                if let Some(to) = s.linked_to {
                    links.insert(id, to);
                }
            }
            map.pair_loaded_links(&links, dx, dy);

            for s in &data.named_locations {
                let (x, y) = shifted(s.x, s.y);
                if let Some(id) = map.add_named_location(x, y) {
                    label(map, NamedRef::NamedLocation(id), s.text_index);
                }
            }
            for s in &data.concourses {
                let (x, y) = shifted(s.x, s.y);
                if let Some(id) = map.add_concourse(x, y) {
                    label(map, NamedRef::Concourse(id), s.text_index);
                }
            }
            for s in &data.parapets {
                let (x, y) = shifted(s.x, s.y);
                map.add_parapet(s.parapet_type, x, y);
            }
            if let Some(pictures) = &data.pictures {
                for place in &pictures.places {
                    if let Some(image) = pictures.images.get(place.image) {
                        map.add_picture(
                            Arc::clone(image),
                            place.x + f64::from(dx),
                            place.y + f64::from(dy),
                        )?;
                    }
                }
            }
            Ok(())
        })
    }

    /// why: a damaged file can link one way only, or to plain track. Such an end is left unlinked, for the author to pair again.
    fn pair_loaded_links(&mut self, links: &BTreeMap<TrackId, [f64; 2]>, dx: i32, dy: i32) {
        let points_at = |to: [f64; 2], x: i32, y: i32| {
            to[0] + f64::from(dx) == f64::from(x) && to[1] + f64::from(dy) == f64::from(y)
        };
        for (&id, &to) in links {
            let Some(track) = self.track(id) else {
                continue;
            };
            if track.kind() != TrackKind::Linked {
                continue;
            }
            let (x, y) = (track.x, track.y);
            let partner = links.iter().find(|&(&other, &back)| {
                self.track(other).is_some_and(|p| {
                    p.kind() == TrackKind::Linked
                        && points_at(to, p.x, p.y)
                        && points_at(back, x, y)
                })
            });
            if let Some((&partner, _)) = partner {
                self.edit_slot(id, |slot| slot.partner = Some(partner));
            }
        }
    }

    pub fn to_serialized(&self) -> SerializedMap {
        let index_of: BTreeMap<TextId, usize> = self
            .texts()
            .enumerate()
            .map(|(i, (id, _))| (id, i))
            .collect();
        let text_index = |element| {
            self.name_of(element)
                .and_then(|id| index_of.get(&id).copied())
        };

        let tracks = self
            .tracks()
            .map(|(id, t)| SerializedTrack {
                data: *t.data(),
                x: t.x,
                y: t.y,
                // why: defaults included, so a reload does not depend on the constructor's seeds.
                main_speed: t.main_speed,
                main_length: t.main_length,
                secondary_speed: t.secondary_speed(),
                secondary_length: t.secondary_length(),
                linked_to: self
                    .linked_partner(id)
                    .and_then(|p| self.track(p))
                    .map(|p| [f64::from(p.x), f64::from(p.y)]),
                preferred_directions: t
                    .has_preferred_direction()
                    .then(|| t.preferred_directions().iter().map(|&p| p.into()).collect()),
                text_index: text_index(NamedRef::Track(id)),
            })
            .collect();

        SerializedMap {
            version: SERIALIZED_MAP_VERSION,
            image_size: self.image_size(),
            tracks,
            named_locations: self
                .named_locations()
                .map(|(id, e)| SerializedNamedElement {
                    x: e.x,
                    y: e.y,
                    text_index: text_index(NamedRef::NamedLocation(id)),
                })
                .collect(),
            concourses: self
                .concourses()
                .map(|(id, e)| SerializedNamedElement {
                    x: e.x,
                    y: e.y,
                    text_index: text_index(NamedRef::Concourse(id)),
                })
                .collect(),
            parapets: self
                .parapets()
                .map(|(_, p)| SerializedParapet {
                    parapet_type: p.parapet_type,
                    x: p.x,
                    y: p.y,
                })
                .collect(),
            texts: self
                .texts()
                .map(|(_, t)| SerializedText {
                    x: t.location_x(),
                    y: t.location_y(),
                    readable_text: t.readable_text().to_owned(),
                    font: t.font().clone(),
                })
                .collect(),
            home: self.home(),
            pictures: self
                .pictures()
                .next()
                .is_some()
                .then(|| serialize_pictures(self.pictures().map(|(_, p)| p))),
        }
    }

    /// The map as the text of a railway file.
    pub fn to_yaml(&self) -> Result<String, YamlError> {
        yaml::to_string(&self.to_serialized())
    }
}
