//! A made-up junction with headcodes, which a railway file has none of, for tests and pictures.

use crate::{
    art::{ArtError, ArtLibrary, Rgb},
    scene::{MapScene, SceneCell, SceneHeadcode, SceneLabel},
};

/// The web app's train colours.
const RUNNING: Rgb = Rgb(0xcb, 0xd5, 0xe1);
const DWELLING: Rgb = Rgb(0x86, 0xef, 0xac);
const AT_SIGNAL: Rgb = Rgb(0x66, 0xff, 0x00);
const SPAD: Rgb = Rgb(0xfd, 0xe0, 0x47);

struct Builder<'a> {
    art: &'a ArtLibrary,
    scene: MapScene,
}

impl Builder<'_> {
    fn put(&mut self, x: i32, y: i32, name: &str) -> Result<(), ArtError> {
        let art = self.art.id(&format!("{name}.svg"))?;
        self.scene.cells.push(SceneCell { x, y, art });
        Ok(())
    }

    /// A straight run of `steps` cells from a starting cell.
    fn run(
        &mut self,
        (x, y): (i32, i32),
        (dx, dy): (i32, i32),
        steps: i32,
        name: &str,
    ) -> Result<(), ArtError> {
        for i in 0..steps {
            self.put(x + dx * i, y + dy * i, name)?;
        }
        Ok(())
    }

    fn label(&mut self, x: i32, y: i32, text: &str) {
        self.scene.labels.push(SceneLabel {
            x: f64::from(x),
            y: f64::from(y),
            text: text.to_owned(),
            point_size: 10.0,
            ..SceneLabel::default()
        });
    }

    fn headcode(&mut self, (x, y): (f64, f64), text: &str, degrees: f64, fill: Rgb) {
        self.scene.headcodes.push(SceneHeadcode {
            x,
            y,
            text: text.to_owned(),
            degrees,
            fill,
        });
    }

    fn main_lines(&mut self) -> Result<(), ArtError> {
        // why: platforms and names go in first, so the rails are drawn over them.
        for x in -5..=4 {
            self.put(x, 0, "platformUpSet")?;
            self.put(x, -3, "platformDownSet")?;
            self.put(x, 1, "platformDownSet")?;
        }
        for x in -3..=2 {
            self.put(x, -1, "concourseSet")?;
        }
        for y in [0, -3] {
            self.run((-24, y), (1, 0), 48, "straightH")?;
        }
        self.put(-25, 0, "exitLeft")?;
        self.put(24, 0, "exitRight")?;
        self.put(-25, -3, "exitLeft")?;
        self.put(24, -3, "exitRight")?;

        // the loop above the up main
        for (x, y, name) in [(-9, 0, "switch1"), (8, 0, "switch2")] {
            self.replace(x, y, name)?;
        }
        self.put(-8, 1, "curve1")?;
        self.run((-7, 1), (1, 0), 14, "straightH")?;
        self.put(7, 1, "curve2")?;

        // the crossover between the two
        self.replace(11, 0, "switch3")?;
        self.put(12, -1, "straightLeftUp")?;
        self.put(13, -2, "straightLeftUp")?;
        self.replace(14, -3, "switch2")?;

        for (x, y, name) in [
            (-12, 0, "signalRight"),
            (6, 0, "signalRight"),
            (-7, -3, "signalLeft"),
            (18, -3, "signalLeft"),
            (6, 1, "signalRight"),
        ] {
            self.replace(x, y, name)?;
        }
        Ok(())
    }

    fn replace(&mut self, x: i32, y: i32, name: &str) -> Result<(), ArtError> {
        let straight = self.art.id("straightH.svg")?;
        self.scene
            .cells
            .retain(|cell| (cell.x, cell.y, cell.art) != (x, y, straight));
        self.put(x, y, name)
    }

    fn branch_and_yard(&mut self) -> Result<(), ArtError> {
        self.replace(-13, -3, "switch4")?;
        self.run((-14, -4), (-1, -1), 4, "straightRightUp")?;
        self.put(-18, -8, "curve7")?;
        self.run((-18, -9), (0, -1), 5, "straightV")?;
        self.put(-18, -14, "bufferDown")?;

        for (row, y) in (-13..=-6).rev().step_by(2).enumerate() {
            let inset = i32::try_from(row).unwrap_or(0);
            self.put(-10 + inset, y, "bufferLeft")?;
            self.run((-9 + inset, y), (1, 0), 30 - inset * 2, "straightH")?;
            self.put(21 - inset, y, "bufferRight")?;
        }
        Ok(())
    }

    /// Eight arms of track, with a train leaving along each.
    fn compass(&mut self, (x, y): (i32, i32)) -> Result<(), ArtError> {
        const ARMS: [(i32, i32, &str, f64); 8] = [
            (1, 0, "straightH", 0.0),
            (1, -1, "straightLeftUp", 45.0),
            (0, -1, "straightV", 90.0),
            (-1, -1, "straightRightUp", 135.0),
            (-1, 0, "straightH", 180.0),
            (-1, 1, "straightLeftUp", 225.0),
            (0, 1, "straightV", 270.0),
            (1, 1, "straightRightUp", 315.0),
        ];
        for (index, (dx, dy, name, degrees)) in ARMS.into_iter().enumerate() {
            self.run((x + dx, y + dy), (dx, dy), 7, name)?;
            let at = (f64::from(x + dx * 4), f64::from(y + dy * 4));
            self.headcode(
                at,
                &format!("{}A{}{}", index + 1, index, index),
                degrees,
                RUNNING,
            );
        }
        Ok(())
    }
}

pub fn scene(art: &ArtLibrary) -> Result<MapScene, ArtError> {
    let mut builder = Builder {
        art,
        scene: MapScene::default(),
    };
    builder.main_lines()?;
    builder.branch_and_yard()?;
    builder.compass((2, 12))?;

    builder.label(-4, 2, "Demo Junction");
    builder.label(-9, -5, "Carriage sidings");
    builder.label(9, 14, "All eight directions");

    builder.headcode((-2.0, 0.0), "1M14", 0.0, DWELLING);
    builder.headcode((2.0, 1.0), "2C07", 0.0, RUNNING);
    builder.headcode((12.5, -1.5), "6E42", 45.0, SPAD);
    builder.headcode((-15.5, -5.5), "5Z99", 135.0, AT_SIGNAL);
    builder.headcode((-18.0, -10.5), "0L55", 90.0, RUNNING);
    Ok(builder.scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_uses_only_art_that_exists() {
        let scene = scene(&ArtLibrary::load().unwrap()).unwrap();
        assert!(scene.cells.len() > 200, "{}", scene.cells.len());
        assert!(scene.headcodes.len() >= 8);
    }
}
