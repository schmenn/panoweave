//! A program at rest must draw the same picture in every frame. Texts that change from frame to frame (an answer
//! taken from the random order of a hash map, a layout that never settles) flicker on the screen. These tests draw
//! every step and window without a real window and compare the texts of many frames.

use super::masks_tests::app_with_photos;
use super::*;

const WARM_UP: usize = 12;
const MEASURED: usize = 40;

/// Everything written in one frame: text, place (tenths of a point) and colour, width.
type Texts = Vec<(String, i64, i64, Color32, i64)>;

fn collect(shape: &egui::Shape, out: &mut Texts) {
    match shape {
        egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
        egui::Shape::Text(t) => {
            let col = t.override_text_color.unwrap_or_else(|| t.galley.job.sections.first().map_or(t.fallback_color, |s| s.format.color));
            out.push((t.galley.text().to_string(), (t.pos.x * 10.0).round() as i64, (t.pos.y * 10.0).round() as i64, col, (t.galley.size().x * 10.0).round() as i64));
        }
        _ => {}
    }
}

struct Screen {
    ctx: egui::Context,
    size: Vec2,
    time: f64,
}

impl Screen {
    fn frame(&mut self, app: &mut PanoApp) -> Texts {
        self.frame_with(app, vec![])
    }

    /// Presses and releases a mouse button at `pos` and returns the texts a few frames later.
    fn click(&mut self, app: &mut PanoApp, pos: Pos2, button: egui::PointerButton) -> Texts {
        let ev = |pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE };
        self.frame_with(app, vec![egui::Event::PointerMoved(pos)]);
        self.frame_with(app, vec![ev(true)]);
        self.frame_with(app, vec![ev(false)]);
        self.frame(app);
        self.frame(app)
    }

    fn frame_with(&mut self, app: &mut PanoApp, events: Vec<egui::Event>) -> Texts {
        self.time += 1.0 / 240.0;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.time), events, ..Default::default() };
        let mut frame = eframe::Frame::_new_kittest();
        let mut out = Texts::new();
        let mut drawn = self.ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame));
        // no graphics card here takes the textures over, and egui insists on that being said
        drawn.textures_delta.clear();
        for s in &drawn.shapes {
            collect(&s.shape, &mut out);
        }
        out
    }
}

fn point(a: usize, b: usize, k: usize) -> ControlPoint {
    let y = -0.2 + 0.05 * k as f64;
    ControlPoint::new(a, b, [0.3, y], [-0.3, y], false)
}

/// Draws until background work (preview, brightness) is done, then compares `MEASURED` frames.
fn changing_texts(app: &mut PanoApp, size: Vec2) -> Vec<String> {
    let ctx = egui::Context::default();
    setup_style(&ctx);
    let mut s = Screen { ctx, size, time: 0.0 };
    let t0 = Instant::now();
    let mut quiet = 0;
    while quiet < WARM_UP {
        assert!(t0.elapsed().as_secs() < 60, "the program never came to rest in step {}", app.step.title());
        s.frame(app);
        if app.busy() || app.preview_rx.is_some() || (app.preview_dirty && app.aligned && app.step == Step::Frame) {
            quiet = 0;
            std::thread::sleep(std::time::Duration::from_millis(2));
        } else {
            quiet += 1;
        }
    }
    let mut last = s.frame(app);
    assert!(!last.is_empty(), "nothing was drawn");
    let mut changes: Vec<String> = Vec::new();
    let mut changed_frames = 0;
    for _ in 0..MEASURED {
        let now = s.frame(app);
        changed_frames += usize::from(now != last);
        for t in now.iter().filter(|t| !last.contains(t)) {
            let line = format!("{t:?}");
            if !changes.contains(&line) {
                changes.push(line);
            }
        }
        last = now;
    }
    // a reading that is renewed now and then (free memory) may move on once
    if changed_frames > 1 { changes } else { Vec::new() }
}

/// Photos in no group, in two groups of the same size, and in one group.
fn point_sets() -> Vec<(&'static str, Vec<ControlPoint>)> {
    let pairs = |p: &[(usize, usize)]| p.iter().flat_map(|&(a, b)| (0..6).map(move |k| point(a, b, k))).collect::<Vec<_>>();
    vec![("no points", vec![]), ("two equal groups", pairs(&[(0, 1), (2, 3)])), ("one group", pairs(&[(0, 1), (1, 2), (2, 3)]))]
}

fn check(what: &str, set_up: impl Fn(&mut PanoApp)) {
    let mut bad = Vec::new();
    for (name, cps) in point_sets() {
        for aligned in [false, true] {
            if aligned && cps.is_empty() {
                continue;
            }
            for size in [Vec2::new(1400.0, 900.0), Vec2::new(1000.0, 640.0)] {
                let mut app = app_with_photos(4);
                app.cps = cps.clone();
                app.matched = true;
                app.aligned = aligned;
                app.needs_align = false;
                set_up(&mut app);
                let b = changing_texts(&mut app, size);
                if !b.is_empty() {
                    bad.push(format!("{what}, {name}, aligned {aligned}, {size:?}: {}", b.join(" | ")));
                }
            }
        }
    }
    assert!(bad.is_empty(), "texts change while nothing happens:\n{}", bad.join("\n"));
}

#[test]
fn the_steps_do_not_flicker() {
    for s in Step::ALL {
        check(s.title(), |app| app.step = s);
    }
}

// without the patch window: it switches the program-wide patch store to live, which other tests share
#[test]
fn the_windows_do_not_flicker() {
    check("connections", |app| app.show_graph = true);
    check("point list", |app| app.show_cp_list = true);
    check("overlap", |app| app.show_overlap = true);
    check("masks", |app| app.mk.open = true);
    check("help", |app| app.show_help = true);
    check("exposure", |app| app.mode = Mode::Exposure);
}

/// Nothing in the top row may lie on top of something else or outside the window, down to the smallest window.
#[test]
fn the_top_row_never_overlaps() {
    let mut bad = Vec::new();
    for w in (720..=1700).step_by(10) {
        for (mode, step) in Step::ALL.iter().map(|s| (Mode::Panorama, *s)).chain([(Mode::Exposure, Step::Photos)]) {
            let mut app = app_with_photos(2);
            (app.mode, app.step) = (mode, step);
            let ctx = egui::Context::default();
            setup_style(&ctx);
            let mut s = Screen { ctx, size: Vec2::new(w as f32, 600.0), time: 0.0 };
            s.frame(&mut app);
            let mut row: Vec<_> = s.frame(&mut app).into_iter().filter(|t| t.2 < 400).map(|t| (t.1, t.1 + t.4, t.0)).collect();
            row.sort();
            assert!(row.len() >= 2, "the top row is missing: {row:?}");
            // 6 points of air between two texts
            bad.extend(row.windows(2).filter(|p| p[0].1 + 60 > p[1].0).map(|p| format!("{w} exposure {}: {:?} / {:?}", mode == Mode::Exposure, p[0], p[1])));
            bad.extend(row.iter().filter(|t| t.0 < 0 || t.1 > w * 10).map(|t| format!("{w} exposure {}: outside {t:?}", mode == Mode::Exposure)));
        }
    }
    assert!(bad.is_empty(), "{} overlaps:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
}

/// The photo menu opens with the three-dot button and with a right click anywhere on the row, also beside the text.
#[test]
fn the_photo_menu_opens_from_the_button_and_the_whole_row() {
    let start = || {
        let app = app_with_photos(3);
        let ctx = egui::Context::default();
        setup_style(&ctx);
        (app, Screen { ctx, size: Vec2::new(1400.0, 900.0), time: 0.0 })
    };
    let (mut app, mut s) = start();
    app.step = Step::Align; // step 1 has three-dot buttons of its own
    s.frame(&mut app);
    let texts = s.frame(&mut app);
    let place = |t: &str| texts.iter().filter(|x| x.0 == t).map(|x| Pos2::new(x.1 as f32 / 10.0 + 4.0, x.2 as f32 / 10.0 + 6.0)).collect::<Vec<_>>();
    let dots = place(IC_MORE);
    assert_eq!(dots.len(), 3, "one button per photo");
    assert!(dots.windows(2).all(|d| d[1].y - d[0].y >= PHOTO_ROW_THUMB.y + 2.0 * PHOTO_ROW_PAD), "the rows overlap: {dots:?}");
    let open = |t: &Texts| t.iter().any(|x| x.0 == "Remove photo") && t.iter().any(|x| x.0 == "2. p1.png");
    assert!(!open(&texts));
    assert!(open(&s.click(&mut app, dots[1], egui::PointerButton::Primary)), "three-dot button");
    // choosing an entry works on that photo
    let t = s.frame(&mut app);
    let e = t.iter().find(|x| x.0 == "Leave out of the panorama").expect("entry");
    s.click(&mut app, Pos2::new(e.1 as f32 / 10.0 + 4.0, e.2 as f32 / 10.0 + 6.0), egui::PointerButton::Primary);
    assert_eq!(app.photos.iter().map(|p| p.enabled).collect::<Vec<_>>(), [true, false, true]);
    // right click on the empty end of the row, left of the button
    let (mut app2, mut s2) = start();
    app2.step = Step::Align;
    s2.frame(&mut app2);
    assert!(open(&s2.click(&mut app2, dots[1] - Vec2::new(30.0, 0.0), egui::PointerButton::Secondary)), "right click");
}
