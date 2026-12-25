//! The map without a screen: saves a picture of it, or times its frames.
//!
//! cargo run -p rail-app --example headless -- --screenshot out.png [--gallery | --railway file] [--zoom 1.1] [--at x,y] [--size 1200,800] [--scale 2] [--dark]
//! cargo run --release -p rail-app --example headless -- --bench 3000
//! cargo run --release -p rail-app --example headless -- --bench "test-data/Lea Valley.railway.yaml"
//!
//! `--operate <scenario folder or railway file> [--timetable file] [--minutes 10] [--show-all]`
//! plays it with automatic routes for that long first, for a picture or, with `--bench operate`,
//! for timing.

use rail_core::{
    enums::ParapetType,
    map::RailMap,
    timetable::{Cell, Timetable},
    track::{SignalAspect, Subtype, TrackData, TrackDataOptions, TrackKind},
};
use rail_sim::{
    disruptions::{FailureKind, RepairBand},
    engine::{Engine, EngineOptions},
    types::{RouteKind, SimCommand},
    view_types::{FailureView, LockedRouteView, PendingRouteView, SimView},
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
    demo, fonts,
    map_view::MapView,
    piece_art::{PieceArt, PieceFlags},
    scene::{MapScene, SceneCell, SceneHeadcode},
    scene_builder::{self, Parapet, Piece, Place, Text},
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
    operate: Option<PathBuf>,
    timetable: Option<PathBuf>,
    minutes: u32,
    show_all: bool,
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
        operate: None,
        timetable: None,
        minutes: 10,
        show_all: false,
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
        if flag == "--show-all" {
            options.show_all = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let pair = || value.split_once(',').ok_or("expected two numbers, a,b");
        match flag.as_str() {
            "--screenshot" => options.screenshot = Some(value.clone()),
            "--bench" => options.bench = Some(value.clone()),
            "--railway" => options.railway = Some(PathBuf::from(&value)),
            "--operate" => options.operate = Some(PathBuf::from(&value)),
            "--timetable" => options.timetable = Some(PathBuf::from(&value)),
            "--minutes" => options.minutes = value.parse()?,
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
    art: Arc<ArtLibrary>,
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
            fonts::register(cx)
        })?;
        let mut built = None;
        let shown = art.clone();
        let window = cx.open_window(
            size(px(options.size.0), px(options.size.1)),
            |window, cx| {
                let map = cx.new(|_| MapView::new(Arc::new(scene), shown));
                built = Some(map.clone());
                cx.new(|cx| base::Root::new(map, window, cx))
            },
        )?;
        let window: AnyWindowHandle = window.into();
        cx.simulate_window_scale_factor_change(window, options.scale);
        let map = built.ok_or("the window was not built")?;
        let mut headless = Self {
            cx,
            window,
            art,
            map,
        };
        headless.frame()?;
        Ok(headless)
    }

    /// Opens a railway file and draws what comes of it.
    fn load(&mut self, path: PathBuf) -> Result<()> {
        let railway = RailMap::from_yaml(&std::fs::read_to_string(path)?)?;
        let scene = scene_builder::from_map(&PieceArt::new(&self.art)?, &railway);
        let map = self.map.clone();
        self.cx.update(|cx| {
            map.update(cx, |map, cx| map.set_scene(Arc::new(scene), cx));
        });
        self.frame()
    }

    fn show(&mut self, view: SimView) {
        let map = self.map.clone();
        self.cx.update(|cx| {
            map.update(cx, |map, cx| map.set_view(Some(Arc::new(view)), cx));
        });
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

/// A scenario being played.
struct Session {
    engine: Engine,
}

impl Session {
    /// Plays a scenario with every automatic route set.
    fn play(what: &std::path::Path, options: &Options) -> Result<(Self, PathBuf)> {
        let folder = what.is_dir();
        let railway = if folder {
            what.join("railway.yaml")
        } else {
            what.to_owned()
        };
        let mut timetable = what.join("timetable.yaml");
        if !timetable.exists() {
            timetable = what.join("timetables/0800.yaml");
        }
        if let Some(given) = &options.timetable {
            timetable.clone_from(given);
        }
        let map = RailMap::from_yaml(&std::fs::read_to_string(&railway)?)?;
        let timetable = Timetable::from_yaml(&std::fs::read_to_string(timetable)?)?;
        let mut session = Self {
            engine: Engine::new(EngineOptions::new(&map, timetable))?,
        };
        session.engine.handle(SimCommand::Run);
        for second in 0..options.minutes * 60 {
            if second % 30 == 0 {
                session.engine.handle(SimCommand::SetAllAutoRoutes);
            }
            session.advance(1.0);
        }
        Ok((session, railway))
    }

    fn advance(&mut self, seconds: f64) {
        self.engine.advance(seconds);
        // why: a message stops the clock until it is closed.
        while let Some(message) = self.engine.view().message {
            self.engine
                .handle(SimCommand::Acknowledge { id: message.id });
        }
    }
}

/// Lays one of everything over the view, to see how each looks.
fn decorate(view: &mut SimView) -> Vec<Cell> {
    let routes: Vec<_> = view.routes.clone();
    let mut segs = routes.iter().map(|route| route.segs.clone());
    if let Some(segs) = segs.next() {
        view.locked_routes.push(LockedRouteView {
            id: "locked".to_owned(),
            segs,
            release_at: view.time + 120.0,
        });
    }
    if let Some(segs) = segs.next() {
        view.pending_route = Some(PendingRouteView {
            kind: RouteKind::Preferred,
            segs,
        });
    }
    view.routes = routes.into_iter().skip(2).collect();
    for (kind, signal) in view.signals.iter_mut().step_by(3).enumerate() {
        match kind % 4 {
            0 => signal.failed = true,
            1 => signal.calling_on = true,
            2 => signal.aspect = 1,
            _ => signal.aspect = 2,
        }
    }
    view.failures = view
        .points
        .iter()
        .take(1)
        .map(|p| FailureView {
            gx: p.gx,
            gy: p.gy,
            kind: FailureKind::Points,
            repair: RepairBand::Unknown,
        })
        .collect();
    for (i, train) in view.trains.iter_mut().enumerate() {
        train.long_service_ref = Some(format!("{}-{}", i + 1, train.headcode));
        if i == 0 {
            train.signaller_control = true;
            train.reminder = Some("note".to_owned());
        }
    }
    view.signals
        .iter()
        .skip(1)
        .step_by(5)
        .take(3)
        .map(|s| Cell { gx: s.gx, gy: s.gy })
        .collect()
}

fn operate_screenshot(art: Arc<ArtLibrary>, path: &str, options: &Options) -> Result<()> {
    let folder = options.operate.as_deref().ok_or("no scenario")?;
    let (session, railway) = Session::play(folder, options)?;
    let mut headless = Headless::open(MapScene::default(), art, options)?;
    headless.load(railway)?;
    let mut view = session.engine.view();
    if options.show_all {
        let marks = decorate(&mut view);
        let map = headless.map.clone();
        headless.cx.update(|cx| {
            map.update(cx, |map, cx| {
                map.set_route_marks(marks, cx);
                map.show_long_refs(true, cx);
            });
        });
    }
    headless.show(view);
    headless.frame()?;
    if let Some(zoom) = options.zoom {
        let at = options.at.unwrap_or((0.0, 0.0));
        headless.look_at(zoom, at);
        headless.frame()?;
    }
    save(&mut headless, path)
}

fn save(headless: &mut Headless, path: &str) -> Result<()> {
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

/// Times frames of a session in play: the whole railway and then close up, panned
/// while the trains slide and a new view comes every tenth of a second.
fn operate_bench(art: Arc<ArtLibrary>, options: &Options) -> Result<()> {
    let folder = options.operate.as_deref().ok_or("no scenario")?;
    let (mut session, railway) = Session::play(folder, options)?;
    let mut headless = Headless::open(MapScene::default(), art, options)?;
    headless.load(railway)?;
    let mut view = session.engine.view();
    if options.show_all {
        decorate(&mut view);
    }
    println!(
        "{}: {} trains, {} signals, {} routes",
        folder.display(),
        view.trains.len(),
        view.signals.len(),
        view.routes.len()
    );
    headless.show(view);
    let whole = headless.camera();
    let map = headless.map.clone();
    let bounds = headless
        .cx
        .update(|cx| map.read(cx).scene().bounds())
        .ok_or("there is nothing to draw")?;
    let middle = (
        f64::from(bounds.min_x + bounds.max_x) / 2.0,
        f64::from(bounds.min_y + bounds.max_y) / 2.0,
    );
    for (name, zoom) in [
        ("operating, whole railway", whole.zoom()),
        ("operating, 40 point cells", 40.0 / CELL_SIZE),
    ] {
        let mut frame = 0u32;
        let mut changes = Vec::new();
        time(&mut headless, name, 600, |headless, along| {
            frame += 1;
            headless.cx.advance_clock(Duration::from_micros(8333));
            // why: twelve frames of a 120 Hz screen to each update.
            if frame.is_multiple_of(12) {
                session.advance(0.1);
                let view = session.engine.view();
                let start = Instant::now();
                headless.show(view);
                changes.push(start.elapsed());
            }
            headless.look_at(zoom, (middle.0 + along * 2.0 + 0.01, middle.1));
        })?;
        changes.sort();
        println!(
            "  a new view: median {:.2} ms, worst {:.2} ms",
            changes
                .get(changes.len() / 2)
                .map_or(0.0, |t| t.as_secs_f64() * 1000.0),
            changes.last().map_or(0.0, |t| t.as_secs_f64() * 1000.0),
        );
    }
    Ok(())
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
    save(&mut headless, path)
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
    if drawn < u64::from(frames) {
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
    match (&options.screenshot, &options.bench, &options.operate) {
        (Some(path), _, Some(_)) => operate_screenshot(art, path, &options),
        (Some(path), _, None) => screenshot(art, path, &options),
        (None, Some(_), Some(_)) => operate_bench(art, &options),
        (None, Some(what), None) => bench(art, what, &options),
        (None, None, _) => Err("give --screenshot <file.png> or --bench <cells|file>".into()),
    }
}
