use super::*;

const PALETTE: Palette = Palette {
    rail: Rgb(1, 2, 3),
    platform: Rgb(4, 5, 6),
};

fn sprite(body: &str) -> Result<Sprite, ArtErrorKind> {
    let svg = format!(r#"<svg xmlns="x" viewBox="0 0 4 4">{body}</svg>"#);
    Sprite::parse("test.svg", &svg).map_err(|error| error.kind)
}

fn alpha(baked: &[u8]) -> Vec<u8> {
    baked
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[3])
        .collect()
}

#[test]
fn every_art_file_is_embedded_and_parses() {
    let library = ArtLibrary::load().unwrap();
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/graphics");
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".svg"))
        .collect();
    names.sort();
    assert_eq!(names.len(), 344);
    assert_eq!(library.len(), 344);
    for name in &names {
        let (width, height) = library.sprite(library.id(name).unwrap()).unwrap().size();
        assert_eq!(width, height, "{name}");
        assert!(width == 16 || width == 24, "{name}");
    }
}

#[test]
fn a_missing_file_is_an_error() {
    let error = ArtLibrary::load().unwrap().id("nothing.svg").unwrap_err();
    assert_eq!(error.kind, ArtErrorKind::Missing);
    assert_eq!(error.to_string(), "art file nothing.svg: no such file");
}

#[test]
fn later_rects_paint_over_earlier_ones_and_y_runs_down() {
    let sprite = sprite(concat!(
        r##"<rect x="0" y="0" width="4" height="2" fill="#FF0000"/>"##,
        r##"<rect x="1" width="1" height="1" fill="#00ff00"/>"##,
        r##"<rect x="0" y="3" width="9" height="9" fill="none"/>"##,
    ))
    .unwrap();
    assert_eq!(sprite.pixel(0, 0), Some(Rgb(255, 0, 0)));
    assert_eq!(sprite.pixel(1, 0), Some(Rgb(0, 255, 0)));
    assert_eq!(sprite.pixel(0, 2), None);
    assert_eq!(sprite.pixel(0, 3), None);
    assert_eq!(sprite.pixel(4, 0), None);
}

#[test]
fn malformed_files_are_typed_errors() {
    use ArtErrorKind::*;
    assert_eq!(
        sprite("<circle r=\"1\"/>"),
        Err(UnexpectedElement("circle".into()))
    );
    assert_eq!(sprite(r#"<rect height="1"/>"#), Err(BadNumber("width")));
    assert_eq!(
        sprite(r#"<rect x="-1" width="1" height="1"/>"#),
        Err(BadNumber("x"))
    );
    assert_eq!(
        sprite(r#"<rect width="1" height="1" fill="red"/>"#),
        Err(BadFill("red".into()))
    );
    assert_eq!(sprite(r#"<rect width="1" height="1">"#), Err(Unclosed));
    let parse = |svg| Sprite::parse("x", svg).map_err(|error| error.kind);
    assert_eq!(parse(""), Err(NoSvgRoot));
    assert_eq!(parse("<html>"), Err(NoSvgRoot));
    assert_eq!(parse(r#"<svg viewBox="0 0 0 4"></svg>"#), Err(BadViewBox));
    assert_eq!(parse(r#"<svg width="4"></svg>"#), Err(BadViewBox));
    assert_eq!(parse(r#"<svg viewBox="0 0 4 4">"#), Err(Unclosed));
}

#[test]
fn only_rail_and_platform_take_theme_colours() {
    let sprite = sprite(concat!(
        r##"<rect x="0" width="1" height="1" fill="#000000"/>"##,
        r##"<rect x="1" width="1" height="1" fill="#cccccc"/>"##,
        r##"<rect x="2" width="1" height="1" fill="#ff0000"/>"##,
    ))
    .unwrap();
    let baked = sprite.bake(4, 4, PALETTE);
    let row: Vec<[u8; 4]> = baked.as_chunks::<4>().0.iter().take(4).copied().collect();
    assert_eq!(
        row,
        [[3, 2, 1, 255], [6, 5, 4, 255], [0, 0, 255, 255], [0; 4]]
    );
}

#[test]
fn growing_keeps_edges_hard() {
    let line = sprite(r##"<rect y="1" width="4" height="1" fill="#000000"/>"##).unwrap();
    for size in 4..40 {
        let alpha = alpha(&line.bake(size, size, PALETTE));
        assert!(alpha.iter().all(|&a| a == 0 || a == 255), "{size}");
        assert!(alpha.contains(&255), "{size}");
    }
}

#[test]
fn shrinking_loses_no_line() {
    for y in 0..4 {
        let line = sprite(&format!(
            r##"<rect y="{y}" width="4" height="1" fill="#000000"/>"##
        ))
        .unwrap();
        for size in 1..4 {
            let total: u32 = alpha(&line.bake(size, size, PALETTE))
                .iter()
                .map(|&a| u32::from(a))
                .sum();
            // a quarter of the picture stays covered, within rounding
            let expected = 255 * size * size / 4;
            assert!(
                total.abs_diff(expected) <= size * size,
                "{y} {size} {total}"
            );
        }
    }
}

/// Which side of the track a pixel is on: 1, -1, or 0 on the centre line.
fn side(lie: TrackLie, x: u32, y: u32) -> i32 {
    let (x, y) = (i64::from(x), i64::from(y));
    let across = match lie {
        TrackLie::Level => 2 * y - 15,
        TrackLie::Upright => 2 * x - 15,
        TrackLie::LeftUpDiagonal => x - y,
        TrackLie::RightUpDiagonal => x + y - 15,
    };
    i32::try_from(across.signum()).unwrap()
}

fn track_of(lie: TrackLie) -> &'static str {
    match lie {
        TrackLie::Level => "straightH.svg",
        TrackLie::Upright => "straightV.svg",
        TrackLie::LeftUpDiagonal => "straightLeftUp.svg",
        TrackLie::RightUpDiagonal => "straightRightUp.svg",
    }
}

fn pixels_of(sprite: &Sprite) -> Vec<(u32, u32)> {
    (0..16)
        .flat_map(|x| (0..16).map(move |y| (x, y)))
        .filter(|&(x, y)| sprite.pixel(x, y).is_some())
        .collect()
}

#[test]
fn a_signal_is_flipped_to_the_other_side_of_a_track_that_stays_put() {
    let art = ArtLibrary::load().unwrap();
    let sprite = |name: &str| art.sprite(art.id(name).unwrap()).unwrap();
    let signals: Vec<&str> = ART_FILES
        .iter()
        .map(|&(name, _)| name)
        .filter(|name| name.starts_with("signal") || name.starts_with("shunt"))
        .collect();
    // why: 8 directions, each red, yellow, double yellow, green, calling on, failed and three shunt.
    assert_eq!(signals.len(), 8 * 9);
    for name in signals {
        let lie = signal_track_lie(name).unwrap();
        let before = sprite(name);
        let after = before.flipped(lie);
        assert_eq!(before.size(), (16, 16), "{name}");
        assert_ne!(&after, before, "{name}");
        assert_eq!(&after.flipped(lie), before, "{name}");
        let track = pixels_of(sprite(track_of(lie)));
        // why: the calling-on lights are drawn over the red signal, so they have no track of their own.
        let rail = (!name.contains("CallingOn")).then_some(Rgb(0, 0, 0));
        for &(x, y) in &track {
            assert_eq!(before.pixel(x, y), rail, "{name} {x},{y}");
            assert_eq!(after.pixel(x, y), rail, "{name} {x},{y}");
        }
        let sides = |sprite: &Sprite| -> std::collections::BTreeSet<i32> {
            pixels_of(sprite)
                .into_iter()
                .filter(|at| !track.contains(at))
                .map(|(x, y)| side(lie, x, y))
                // why: some diagonals fill the corner of the track, which the plain track leaves out.
                .filter(|&side| side != 0)
                .collect()
        };
        let was = sides(before);
        assert_eq!(was.len(), 1, "{name}");
        assert_eq!(
            sides(&after),
            was.iter().map(|side| -side).collect(),
            "{name}"
        );
    }
}

#[test]
fn only_signals_have_a_side() {
    assert_eq!(signal_track_lie("aspectShunt.svg"), None);
    assert_eq!(signal_track_lie("straightH.svg"), None);
    assert_eq!(
        signal_track_lie("shuntLeftDownRed.svg"),
        Some(TrackLie::RightUpDiagonal)
    );
}
