//! The window without a screen: saves a picture of it, or times its frames.
//!
//! cargo run -p rail-app --example headless -- --screenshot out.png [--gallery | --railway file] [--zoom 1.1] [--at x,y] [--size 1200,800] [--scale 2] [--dark]
//! cargo run --release -p rail-app --example headless -- --bench 3000
//! cargo run --release -p rail-app --example headless -- --bench "test-data/Lea Valley.railway.yaml"

use rail_core::{
    enums::ParapetType,
    track::{SignalAspect, Subtype, TrackData, TrackDataOptions, TrackKind},
};
use std::{
    error::Error,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, HeadlessAppContext,
    assets::Assets,
    base,
    component::{Theme, ThemeMode},
    platform::{current_headless_renderer, current_platform},
    px, size,
    test::TestWindowExt as _,
};
use rail_app::{
    art::{ArtLibrary, Rgb},
    camera::{CELL_SIZE, Camera, MAX_ZOOM, MIN_ZOOM, vec2},
    demo,
    map_view::MapView,
    piece_art::{PieceArt, PieceFlags},
    railway::Source,
    scene::{MapScene, SceneCell, SceneHeadcode},
    scene_builder::{self, Parapet, Piece, Place, Text},
    shell::{self, Shell},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Options {
    screenshot: Option<String>,
    bench: Option<String>,
    railway: Option<PathBuf>,
    zoom: Option<f64>,
    at: Option<(f64, f64)>,
    size: (f32, f32),
    scale: f32,
    dark: bool,
    gallery: bool,
}

fn options() -> Result<Options> {
    let mut options = Options {
        screenshot: None,
        bench: None,
        railway: None,
        zoom: None,
        at: None,
        size: (1200.0, 800.0),
        scale: 2.0,
        dark: false,
        gallery: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--dark" {
            options.dark = true;
            continue;
        }
        if flag == "--gallery" {
            options.gallery = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let pair = || value.split_once(',').ok_or("expected two numbers, a,b");
        match flag.as_str() {
            "--screenshot" => options.screenshot = Some(value.clone()),
            "--bench" => options.bench = Some(value.clone()),
            "--railway" => options.railway = Some(PathBuf::from(&value)),
            "--zoom" => options.zoom = Some(value.parse()?),
            "--scale" => options.scale = value.parse()?,
            "--at" => options.at = Some((pair()?.0.parse()?, pair()?.1.parse()?)),
            "--size" => options.size = (pair()?.0.parse()?, pair()?.1.parse()?),
            _ => return Err(format!("unknown flag {flag}").into()),
        }
    }
    Ok(options)
}

struct Headless {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    map: Entity<MapView>,
}

impl Headless {
    fn open(scene: MapScene, art: Arc<ArtLibrary>, options: &Options) -> Result<Self> {
        let mut cx = HeadlessAppContext::with_platform(
            current_platform(true).text_system(),
            Arc::new(Assets),
            current_headless_renderer,
        );
        let mode = if options.dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        cx.update(|cx| {
            gpui_kit::init(cx);
            Theme::change(mode, None, cx);
            shell::init(cx)
        })?;
        let mut built = None;
        let window = cx.open_window(
            size(px(options.size.0), px(options.size.1)),
            |window, cx| {
                let shell = cx.new(|cx| Shell::new(Arc::new(scene), art, window, cx));
                built = Some(shell.clone());
                cx.new(|cx| base::Root::new(shell, window, cx))
            },
        )?;
        let window: AnyWindowHandle = window.into();
        cx.simulate_window_scale_factor_change(window, options.scale);
        let shell: Entity<Shell> = built.ok_or("the window was not built")?;
        let map = cx.update(|cx| shell.read(cx).map().clone());
        let mut headless = Self {
            cx,
            window,
            shell,
            map,
        };
        headless.frame()?;
        Ok(headless)
    }

    /// Opens a railway file as the app does, and draws what comes of it.
    fn load(&mut self, path: PathBuf) -> Result<()> {
        let shell = self.shell.clone();
        self.cx.update_window(self.window, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.open(Source::File(path), window, cx));
        })?;
        self.frame()
    }

    fn frame(&mut self) -> Result<()> {
        self.cx.run_until_parked();
        self.cx
            .update_window(self.window, |_, window, cx| window.render_frame(cx))?;
        Ok(())
    }

    /// Zooms to `zoom` with the grid point `at` in the middle.
    fn look_at(&mut self, zoom: f64, at: (f64, f64)) {
        let map = self.map.clone();
        self.cx.update(|cx| {
            map.update(cx, |map, cx| {
                let bounds = map.bounds();
                let pan = vec2(
                    f64::from(f32::from(bounds.size.width)) / 2.0 - at.0 * CELL_SIZE * zoom,
                    f64::from(f32::from(bounds.size.height)) / 2.0 + at.1 * CELL_SIZE * zoom,
                );
                map.set_camera(Camera::new(zoom, pan), cx);
            });
        });
    }

    fn camera(&mut self) -> Camera {
        let map = self.map.clone();
        self.cx.update(|cx| map.read(cx).camera())
    }
}

const COLUMNS: i32 = 16;

/// One of every kind and subtype, a row or two to each, then the variants.
fn gallery_scene(art: &ArtLibrary) -> Result<MapScene> {
    let plain = TrackDataOptions::default();
    let platforms = TrackDataOptions {
        platform1: true,
        platform2: true,
        ..plain
    };
    let shunt = TrackDataOptions {
        aspect: SignalAspect::Shunt.value(),
        ..plain
    };
    let crossing = TrackDataOptions {
        level_crossing: true,
        ..plain
    };
    let off = PieceFlags::default();
    let on = PieceFlags {
        named: true,
        linked: true,
    };

    let mut pieces: Vec<(i32, i32, TrackData, PieceFlags)> = Vec::new();
    let mut titles: Vec<(i32, String)> = Vec::new();
    let mut y = 0;
    let mut row = |title: &str, subtypes: Vec<Subtype>, options, flags| {
        titles.push((y, title.to_owned()));
        let mut x = 0;
        for subtype in subtypes {
            if x >= COLUMNS {
                x = 0;
                y -= 2;
            }
            pieces.push((x * 2, y, TrackData::with_options(subtype, options), flags));
            x += 1;
        }
        y -= 2;
    };
    for &kind in TrackKind::ALL {
        row(kind.as_str(), Subtype::of_kind(kind), plain, on);
    }
    row(
        "link unset",
        Subtype::of_kind(TrackKind::Linked),
        plain,
        off,
    );
    row(
        "bridge unset",
        Subtype::of_kind(TrackKind::BridgeUnderpass),
        plain,
        off,
    );
    row("shunt", Subtype::of_kind(TrackKind::Signal), shunt, on);
    row(
        "crossing",
        Subtype::of_kind(TrackKind::Straight),
        crossing,
        on,
    );
    let slotted = || {
        TrackKind::ALL
            .iter()
            .flat_map(|&kind| Subtype::of_kind(kind))
            .filter(|subtype| subtype.platform_slots().is_some())
            .collect::<Vec<_>>()
    };
    row("platforms", slotted(), platforms, on);
    row("unnamed", slotted(), platforms, off);

    let place = |x, named| Place { x, y, named };
    let locations = [place(0, true), place(2, false)];
    let concourses = [place(4, true), place(6, false)];
    titles.push((y, "places".to_owned()));
    let parapet_row = y - 2;
    titles.push((parapet_row, "parapet".to_owned()));
    let parapets: Vec<Parapet> = (0..)
        .zip(ParapetType::ALL)
        .map(|(i, &parapet)| Parapet {
            x: (i % COLUMNS) * 2,
            y: parapet_row - (i / COLUMNS) * 2,
            parapet,
        })
        .collect();

    let style = |x, text, bold, italic, underline, strikethrough, color| Text {
        x,
        y: f64::from(parapet_row - 4),
        text,
        point_size: 12.0,
        bold,
        italic,
        underline,
        strikethrough,
        color,
        ..Text::default()
    };
    let styles = [
        style(0.0, "Regular WA1gq", false, false, false, false, None),
        style(6.0, "Bold", true, false, false, false, None),
        style(9.0, "Italic", false, true, false, false, None),
        style(12.0, "Both", true, true, false, false, None),
        style(15.0, "Underline", false, false, true, false, None),
        style(20.0, "Struck", false, false, false, true, None),
        style(24.0, "Green", false, false, false, false, Some("#008000")),
    ];
    let mut scene = scene_builder::build(
        &PieceArt::new(art)?,
        pieces.iter().map(|(x, y, data, flags)| Piece {
            x: *x,
            y: *y,
            data,
            flags: *flags,
        }),
        locations,
        concourses,
        parapets,
        titles
            .iter()
            .map(|(y, title)| Text {
                x: -7.0,
                y: f64::from(*y),
                text: title,
                point_size: 10.0,
                ..Text::default()
            })
            .chain(styles),
    );
    for (i, degrees) in (0u32..).zip([0.0, 45.0, 90.0, 135.0]) {
        scene.headcodes.push(SceneHeadcode {
            x: f64::from(10 + i * 3),
            y: f64::from(parapet_row - 6),
            text: "1O0Il8".to_owned(),
            degrees,
            fill: Rgb(0xcb, 0xd5, 0xe1),
        });
    }
    Ok(scene)
}

fn screenshot(art: Arc<ArtLibrary>, path: &str, options: &Options) -> Result<()> {
    let scene = if options.gallery {
        gallery_scene(&art)?
    } else if options.railway.is_some() {
        MapScene::default()
    } else {
        demo::scene(&art)?
    };
    let mut headless = Headless::open(scene, art, options)?;
    if let Some(railway) = &options.railway {
        headless.load(railway.clone())?;
    }
    if let Some(zoom) = options.zoom {
        headless.look_at(zoom, options.at.unwrap_or((0.0, 0.0)));
        headless.frame()?;
    }
    let window = headless.window;
    headless.cx.capture_screenshot(window)?.save(path)?;
    let map = headless.map.clone();
    let (painted, bounds) = headless
        .cx
        .update(|cx| (map.read(cx).painted(), map.read(cx).scene().bounds()));
    let zoom = headless.camera().zoom();
    println!("{path}: zoom {zoom:.3}, {painted:?}, {bounds:?}");
    Ok(())
}

/// Rows of track across a square, with a signal and a platform here and there.
fn bench_scene(art: &ArtLibrary, cells: usize) -> Result<MapScene> {
    let pieces = [
        "straightH",
        "straightH",
        "straightH",
        "signalRight",
        "straightH",
        "platformUpSet",
        "straightLeftUp",
        "curve1",
    ]
    .iter()
    .map(|name| art.id(&format!("{name}.svg")))
    .collect::<std::result::Result<Vec<_>, _>>()?;
    let side = (1..).find(|side| side * side >= cells).unwrap_or(1);
    let mut scene = demo::scene(art)?;
    scene.cells.clear();
    scene.labels.clear();
    scene.headcodes.truncate(12);
    for (i, code) in (0u32..).zip(&mut scene.headcodes) {
        // why: in the middle, so they are on screen at every zoom.
        code.x = side as f64 / 2.0 + f64::from(i % 4) * 3.0 - 4.5;
        code.y = side as f64 / 2.0 + f64::from(i / 4) * 2.0 - 2.0;
    }
    for (i, &art) in (0..cells).zip(pieces.iter().cycle()) {
        scene.cells.push(SceneCell {
            x: i32::try_from(i % side)?,
            y: i32::try_from(i / side)?,
            art,
        });
    }
    Ok(scene)
}

/// A 120 Hz screen's time for one frame.
const BUDGET: Duration = Duration::from_micros(8333);

/// Runs `step` for each frame, and reports the CPU time the frames took.
fn time(
    headless: &mut Headless,
    name: &str,
    frames: u32,
    mut step: impl FnMut(&mut Headless, f64),
) -> Result<()> {
    let map = headless.map.clone();
    let drawn = |headless: &mut Headless| headless.cx.update(|cx| map.read(cx).painted().frames);
    let before = drawn(headless);
    let mut times = Vec::new();
    let mut cells = Vec::new();
    for i in 0..frames {
        let along = f64::from(i) / f64::from(frames);
        // why: a test-mode GPUI draws as soon as an update ends, so the step is the frame.
        let start = Instant::now();
        step(headless, along);
        times.push(start.elapsed());
        cells.push(headless.cx.update(|cx| map.read(cx).painted().cells));
    }
    let drawn = drawn(headless) - before;
    if drawn != u64::from(frames) {
        return Err(format!("{name}: {drawn} frames were drawn for {frames} steps").into());
    }
    let over = times.iter().filter(|&&time| time > BUDGET).count();
    times.sort();
    cells.sort();
    let at = |percent: usize| {
        let index = (times.len() * percent / 100).min(times.len().saturating_sub(1));
        times
            .get(index)
            .map_or(0.0, |time| time.as_secs_f64() * 1000.0)
    };
    println!(
        "{name}: {frames} frames, {} cells painted (median), median {:.2} ms, 95th {:.2} ms, worst {:.2} ms, {over} over 8.33 ms",
        cells.get(cells.len() / 2).copied().unwrap_or_default(),
        at(50),
        at(95),
        at(100),
    );
    Ok(())
}

fn bench(art: Arc<ArtLibrary>, what: &str, options: &Options) -> Result<()> {
    let mut headless = match what.parse::<usize>() {
        Ok(cells) => Headless::open(bench_scene(&art, cells)?, art, options)?,
        Err(_) => {
            let mut headless = Headless::open(MapScene::default(), art, options)?;
            let start = Instant::now();
            headless.load(PathBuf::from(what))?;
            println!(
                "opened and drew the first frame in {:.0} ms",
                start.elapsed().as_secs_f64() * 1000.0
            );
            headless
        }
    };
    let map = headless.map.clone();
    let (bounds, path, count) = headless.cx.update(|cx| {
        let scene = map.read(cx).scene();
        (scene.bounds(), scene.path_across(), scene.cells.len())
    });
    let bounds = bounds.ok_or("there is nothing to draw")?;
    println!(
        "{what}: {count} cells drawn from, {bounds:?}, {}x{} points at scale {}",
        options.size.0, options.size.1, options.scale
    );
    let middle = (
        f64::from(bounds.min_x + bounds.max_x) / 2.0,
        f64::from(bounds.min_y + bounds.max_y) / 2.0,
    );
    let whole = headless.camera();
    println!("opens at zoom {:.3}", whole.zoom());

    let width = f64::from(bounds.max_x - bounds.min_x);
    // why: there and back, a new camera every frame.
    let there_and_back = |along: f64| 1.0 - (2.0 * along - 1.0).abs();
    time(
        &mut headless,
        "pan, whole railway",
        600,
        |headless, along| {
            // why: a quarter of the width each side, so most of it stays in view.
            let x = middle.0 + (there_and_back(along) - 0.5) * width / 2.0 + along * 0.01;
            headless.look_at(whole.zoom(), (x, middle.1));
        },
    )?;
    let close = 40.0 / CELL_SIZE;
    time(
        &mut headless,
        "pan, 40 point cells",
        600,
        |headless, along| {
            let index = there_and_back(along) * path.len().saturating_sub(1) as f64;
            let (x, y) = path.get(index as usize).copied().unwrap_or(middle);
            headless.look_at(close, (x + index.fract(), y));
        },
    )?;
    // why: from one limit to the other and back, so nearly every frame has cells of a new size.
    for (name, at) in [
        ("zoom sweep, on the middle", middle),
        (
            "zoom sweep, on a station",
            path.get(path.len() / 3).copied().unwrap_or(middle),
        ),
    ] {
        headless.look_at(MIN_ZOOM, at);
        headless.frame()?;
        time(&mut headless, name, 600, |headless, along| {
            let along = there_and_back(along + 0.5 / 600.0);
            headless.look_at(MIN_ZOOM * (MAX_ZOOM / MIN_ZOOM).powf(along), at);
        })?;
    }

    headless.look_at(whole.zoom(), middle);
    headless.frame()?;
    let before = headless.cx.update(|cx| map.read(cx).painted());
    for _ in 0..600 {
        headless.cx.advance_clock(Duration::from_millis(100));
        headless.cx.run_until_parked();
    }
    let after = headless.cx.update(|cx| map.read(cx).painted());
    println!(
        "still for 60 s of the app's clock: {} frames drawn; image cache {:.1} MiB",
        after.frames - before.frames,
        after.cache_bytes as f64 / 1048576.0
    );

    for (name, zoom) in [("whole", whole.zoom()), ("40 point cells", close)] {
        headless.look_at(zoom, middle);
        headless.frame()?;
        let window = headless.window;
        let start = Instant::now();
        for _ in 0..20 {
            headless.cx.capture_screenshot(window)?;
        }
        println!(
            "GPU draw and copy back, {name}: mean {:.2} ms",
            start.elapsed().as_secs_f64() * 50.0
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let options = options()?;
    let art = Arc::new(ArtLibrary::load()?);
    match (&options.screenshot, &options.bench) {
        (Some(path), _) => screenshot(art, path, &options),
        (None, Some(what)) => bench(art, what, &options),
        (None, None) => Err("give --screenshot <file.png> or --bench <cells|file>".into()),
    }
}
