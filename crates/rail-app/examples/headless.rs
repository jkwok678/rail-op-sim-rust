//! The window without a screen: saves a picture of it, or times its frames.
//!
//! cargo run -p rail-app --example headless -- --screenshot out.png [--zoom 1.1] [--at x,y] [--size 1200,800] [--scale 2] [--dark]
//! cargo run --release -p rail-app --example headless -- --bench 3000

use std::{
    error::Error,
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
    art::ArtLibrary,
    camera::{CELL_SIZE, Camera, vec2},
    demo,
    map_view::MapView,
    scene::{MapScene, SceneCell},
    shell::{self, Shell},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Options {
    screenshot: Option<String>,
    bench: Option<usize>,
    zoom: Option<f64>,
    at: Option<(f64, f64)>,
    size: (f32, f32),
    scale: f32,
    dark: bool,
}

fn options() -> Result<Options> {
    let mut options = Options {
        screenshot: None,
        bench: None,
        zoom: None,
        at: None,
        size: (1200.0, 800.0),
        scale: 2.0,
        dark: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--dark" {
            options.dark = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let pair = || value.split_once(',').ok_or("expected two numbers, a,b");
        match flag.as_str() {
            "--screenshot" => options.screenshot = Some(value.clone()),
            "--bench" => options.bench = Some(value.parse()?),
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
        let mut map = None;
        let window = cx.open_window(
            size(px(options.size.0), px(options.size.1)),
            |window, cx| {
                let shell = cx.new(|cx| Shell::new(Arc::new(scene), art, window, cx));
                map = Some(shell.read(cx).map().clone());
                cx.new(|cx| base::Root::new(shell, window, cx))
            },
        )?;
        let window: AnyWindowHandle = window.into();
        cx.simulate_window_scale_factor_change(window, options.scale);
        let map = map.ok_or("the window was not built")?;
        let mut headless = Self { cx, window, map };
        headless.frame()?;
        Ok(headless)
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
}

fn screenshot(art: Arc<ArtLibrary>, path: &str, options: &Options) -> Result<()> {
    let scene = demo::scene(&art)?;
    let mut headless = Headless::open(scene, art, options)?;
    if let Some(zoom) = options.zoom {
        headless.look_at(zoom, options.at.unwrap_or((0.0, 0.0)));
        headless.frame()?;
    }
    let window = headless.window;
    headless.cx.capture_screenshot(window)?.save(path)?;
    let map = headless.map.clone();
    let (zoom, painted) = headless
        .cx
        .update(|cx| (map.read(cx).camera().zoom(), map.read(cx).painted()));
    println!("{path}: zoom {zoom:.3}, {painted:?}");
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

struct Timing {
    median: Duration,
    worst: Duration,
}

fn time(
    headless: &mut Headless,
    mut step: impl FnMut(&mut Headless, u32),
) -> Result<(Timing, usize)> {
    const FRAMES: u32 = 200;
    let map = headless.map.clone();
    let drawn = |headless: &mut Headless| headless.cx.update(|cx| map.read(cx).painted().frames);
    let before = drawn(headless);
    let mut times = Vec::new();
    for i in 0..FRAMES {
        // why: a test-mode GPUI draws as soon as an update ends, so the step is the frame.
        let start = Instant::now();
        step(headless, i);
        times.push(start.elapsed());
    }
    let frames = drawn(headless) - before;
    if frames != u64::from(FRAMES) {
        return Err(format!("{frames} frames were drawn for {FRAMES} steps").into());
    }
    times.sort();
    let timing = Timing {
        median: times.get(times.len() / 2).copied().unwrap_or_default(),
        worst: times.last().copied().unwrap_or_default(),
    };
    let cells = headless.cx.update(|cx| map.read(cx).painted().cells);
    Ok((timing, cells))
}

fn bench(art: Arc<ArtLibrary>, cells: usize, options: &Options) -> Result<()> {
    let scene = bench_scene(&art, cells)?;
    let mut headless = Headless::open(scene, art, options)?;
    let side = (cells as f64).sqrt();
    let middle = (side / 2.0, side / 2.0);
    println!(
        "{cells} cells, {}x{} points at scale {}",
        options.size.0, options.size.1, options.scale
    );
    let report = |name: &str, (timing, painted): (Timing, usize)| {
        println!(
            "{name}: {painted} cells painted, median {:.2} ms, worst {:.2} ms",
            timing.median.as_secs_f64() * 1000.0,
            timing.worst.as_secs_f64() * 1000.0
        );
    };

    let fitted = headless.cx.update({
        let map = headless.map.clone();
        move |cx| map.read(cx).camera().zoom()
    });
    for (name, zoom) in [("pan, fitted", fitted), ("pan, zoom 1.25", 1.25)] {
        headless.look_at(zoom, middle);
        headless.frame()?;
        let timed = time(&mut headless, |headless, i| {
            headless.look_at(zoom, (middle.0 + f64::from((i + 1) % 20) * 0.1, middle.1));
        })?;
        report(name, timed);
    }
    let timed = time(&mut headless, |headless, i| {
        headless.look_at(fitted.max(0.4) + f64::from(i + 1) * 0.004, middle);
    })?;
    report("zooming, new sizes every frame", timed);

    let window = headless.window;
    let start = Instant::now();
    for _ in 0..20 {
        headless.cx.capture_screenshot(window)?;
    }
    println!(
        "GPU draw and copy back: mean {:.2} ms",
        start.elapsed().as_secs_f64() * 50.0
    );
    Ok(())
}

fn main() -> Result<()> {
    let options = options()?;
    let art = Arc::new(ArtLibrary::load()?);
    match (&options.screenshot, options.bench) {
        (Some(path), _) => screenshot(art, path, &options),
        (None, Some(cells)) => bench(art, cells, &options),
        (None, None) => Err("give --screenshot <file.png> or --bench <cells>".into()),
    }
}
