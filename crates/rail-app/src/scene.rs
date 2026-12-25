//! What the map draws, as plain data. Positions are grid cells with +Y up.

use std::{collections::BTreeMap, sync::Arc};

use rail_core::{
    map::{HomeView, PictureId, TextId, pictures::PictureImage},
    track::TrackKind,
};

use crate::{
    art::{ArtId, Rgb},
    camera::CellRange,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneCell {
    pub x: i32,
    pub y: i32,
    pub art: ArtId,
}

/// Level text, starting at its grid point and centred on it vertically.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneLabel {
    pub x: f64,
    pub y: f64,
    pub text: String,
    /// In RailOS pixels.
    pub point_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    /// `None` follows the theme's text colour.
    pub color: Option<Rgb>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneHeadcode {
    /// Grid coordinates of the middle of the plate, which may lie between cells.
    pub x: f64,
    pub y: f64,
    pub text: String,
    /// The direction of travel on screen, in degrees clockwise from rightwards.
    pub degrees: f64,
    pub fill: Rgb,
}

/// A picture behind the track. `x` and `y` are its top left corner, and the size is in cells.
#[derive(Clone, Debug, PartialEq)]
pub struct ScenePicture {
    pub id: PictureId,
    pub image: Arc<PictureImage>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A cell with track, for what operate mode draws over it and what a click there means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneTrack {
    /// Where its own art, and its level crossing's, come in [`MapScene::cells`].
    pub base: Option<usize>,
    pub crossing: Option<usize>,
    pub kind: TrackKind,
    pub level_crossing: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapScene {
    /// Painted in order, so what shares a cell stacks from first to last.
    pub cells: Vec<SceneCell>,
    pub labels: Vec<SceneLabel>,
    /// Which label of the map each of `labels` is, when the scene came from one.
    pub label_ids: Vec<TextId>,
    /// Behind everything else, later ones over earlier ones.
    pub pictures: Vec<ScenePicture>,
    /// Where in `cells` what is drawn over the track begins.
    pub above_track: usize,
    pub headcodes: Vec<SceneHeadcode>,
    pub tracks: BTreeMap<(i32, i32), SceneTrack>,
    /// The view the railway opens on; without one it opens fitted.
    pub home: Option<HomeView>,
}

impl MapScene {
    /// The block of cells the railway covers, which is what "fit" frames. A label
    /// counts by its position alone, as its width is known only once drawn.
    pub fn bounds(&self) -> Option<CellRange> {
        // why: `as` saturates, which is right for a position far off any map.
        let labels = self.labels.iter().flat_map(|label| {
            [
                (label.x.floor() as i32, label.y.floor() as i32),
                (label.x.ceil() as i32, label.y.ceil() as i32),
            ]
        });
        // why: the cells whose outer edges hold the picture.
        let pictures = self.pictures.iter().flat_map(|p| {
            [
                (
                    (p.x + 0.5).floor() as i32,
                    (p.y - p.height + 0.5).floor() as i32,
                ),
                (
                    (p.x + p.width - 0.5).ceil() as i32,
                    (p.y - 0.5).ceil() as i32,
                ),
            ]
        });
        CellRange::containing(
            self.cells
                .iter()
                .map(|cell| (cell.x, cell.y))
                .chain(labels)
                .chain(pictures),
        )
    }

    /// The middle row of the cells in each column, left to right, which a close
    /// scripted pan follows so that it stays over the railway.
    pub fn path_across(&self) -> Vec<(f64, f64)> {
        let mut columns = BTreeMap::<i32, Vec<i32>>::new();
        for cell in &self.cells {
            columns.entry(cell.x).or_default().push(cell.y);
        }
        columns
            .into_iter()
            .map(|(x, mut rows)| {
                rows.sort_by_key(|&row| row);
                let y = rows.get(rows.len() / 2).copied().unwrap_or_default();
                (f64::from(x), f64::from(y))
            })
            .collect()
    }
}
