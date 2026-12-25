use super::*;

fn demo_clock() -> &'static Instant {
    static T: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    T.get_or_init(Instant::now)
}

impl PanoApp {
    /// Screenshot and demo automation of the headless drivers (`--screenshot`, `--demo`).
    pub(super) fn automation(&mut self, ctx: &egui::Context) {
        self.frames += 1;
        if let Some(d) = self.demo.clone() {
            self.demo_drive(ctx, &d);
        }
        self.screenshot_drive(ctx);
    }

    fn demo_drive(&mut self, ctx: &egui::Context, d: &str) {
        self.demo_start(ctx, d);
        // after the sample photos are in, continue the chain
        if self.auto_chain && !self.busy() && !self.photos.is_empty() && !self.matched {
            self.create_auto();
        }
        self.demo_render(d);
        self.demo_select_point(d);
        self.demo_goto_step(d);
    }

    /// First frame: prepare the window for the chosen demo and load the sample photos.
    fn demo_start(&mut self, ctx: &egui::Context, d: &str) {
        if !self.demo_started {
            self.demo_started = true;
            if d == "patches" || d == "patchdetail" {
                // the screenshot only shows the main window, so the patch window is embedded;
                // it is open from the start so the live preview runs during the matching
                if self.screenshot.is_some() {
                    ctx.set_embed_viewports(true);
                }
                self.patch_win.open = true;
            }
            self.show_cp_list = d == "cplist";
            self.show_overlap = d == "overlap";
            if d == "export" && self.screenshot.is_some() {
                self.out_path = "panorama.jpg".into(); // no folders of this computer in a picture
            }
            self.show_graph = d == "connections";
            match d {
                "exposure" => {
                    self.mode = Mode::Exposure;
                    self.load_bracket_sample();
                }
                "photos" => self.load_sample(),
                _ => {
                    self.auto_chain = true;
                    if !self.busy() && self.photos.is_empty() {
                        self.load_sample();
                    }
                }
            }
        }
    }

    /// `render` demo: export once (twice with PW_OUT2).
    fn demo_render(&mut self, d: &str) {
        if d == "render" && !self.busy() && !self.gains_pending() && self.aligned && self.last_output.is_none() && !self.render_started {
            self.render_started = true;
            // experiments: PW_SAVE_PROJECT=<file.pwproj> keeps the alignment, a .pwproj on the command line loads it again (no new alignment)
            if let Ok(p) = std::env::var("PW_SAVE_PROJECT") {
                self.save_project(PathBuf::from(p));
            }
            self.step = Step::Export;
            self.out_scale = std::env::var("PW_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(50.0);
            self.out_path = std::env::current_dir().unwrap_or_default().join("shots").join("demo_render.jpg").to_string_lossy().to_string();
            // experiments: PW_OUT=<file.png|tif|jpg> chooses file and format, PW_LOWMEM=1 the low-memory export
            if let Ok(o) = std::env::var("PW_OUT") {
                self.out_format = match std::path::Path::new(&o).extension().and_then(|e| e.to_str()) {
                    Some("png") => OutFormat::Png,
                    Some("tif") | Some("tiff") => OutFormat::Tiff,
                    _ => OutFormat::Jpeg,
                };
                self.out_path = o;
            }
            // experiments: PW_NEAR_SEAMS_APPLY=1 applies the near-object masks proposed for the alignment before exporting
            if std::env::var("PW_NEAR_SEAMS_APPLY").is_ok_and(|v| v == "1") {
                let layers = self.near_layers();
                for r in &layers.regions {
                    eprintln!("near seams: region {} ({:?} {:?} / {:?})", r.text(), r.source, r.mask_a.bbox(), r.mask_b.bbox());
                }
                let plan = crate::near_seams::plan(&layers, self.photos.len(), &crate::near_seams::NearSeamConfig::default().with_env());
                for o in &plan {
                    for (p, m) in &o.photos {
                        eprintln!("near seams:   photo {}: {} outline points", p + 1, m.len());
                    }
                    eprintln!("near seams: {}", o.text());
                }
                eprintln!("near seams: {} mask strokes added", self.apply_near_seams(&plan));
            }
            self.run_render();
        }
        // PW_OUT2=<file>: after the first export, the same alignment is exported again (with another
        // PW_EXPORT_MB it shows that the memory does not change the picture)
        if d == "render" && self.render_started && !self.busy() && self.last_output.is_some() && !self.second_render_started
            && let Ok(o2) = std::env::var("PW_OUT2") {
                self.second_render_started = true;
                // SAFETY: as below, UI thread only
                unsafe { std::env::remove_var("PW_OLD_EXPORT") };
                if let Ok(v) = std::env::var("PW_SEAMS2") {
                    // SAFETY: as below
                    unsafe { std::env::set_var("PW_SEAMS", v) };
                }
                if let Some(mb) = std::env::var("PW_EXPORT_MB2").ok().and_then(|v| v.parse::<u64>().ok()) {
                    // SAFETY: the demo runs on the UI thread, the worker threads do not read this variable
                    unsafe { std::env::set_var("PW_EXPORT_MB", mb.to_string()) };
                }
                self.out_path = o2;
                self.last_output = None;
                self.run_render();
            }
    }

    /// `pointsel` / `pointdrag` demos: show a selected point zoomed in.
    fn demo_select_point(&mut self, d: &str) {
        if !self.busy() && self.aligned && (d == "pointsel" || d == "pointdrag") && self.pe.selected.is_none() {
            // show a selected point zoomed in (for checking the frames)
            self.step = Step::Points;
            let (a, b) = (self.pe.a, self.pe.b);
            if let Some(k) = (0..self.cps.len()).find(|&k| self.cps[k].a == a && self.cps[k].b == b) {
                self.pe.selected = Some(k);
                self.pe.moving = Some(Pane::B);
                let pa = self.to_px(a, self.cps[k].pa);
                let pb = self.to_px(b, self.cps[k].pb);
                for (i, p) in [(0usize, pa), (1, pb)] {
                    let idx = if i == 0 { a } else { b };
                    self.pe.views[i] = PaneView { zoom: 6.0, center: Vec2::new(p.0 as f32, p.1 as f32), key: idx + 1 };
                }
                if d == "pointdrag" {
                    self.pe.dragging = Some((k, Pane::B));
                }
            }
        }
    }

    /// Jump to the step the demo shows.
    fn demo_goto_step(&mut self, d: &str) {
        if !self.busy() && self.aligned {
            match d {
                "points" | "pointsel" | "pointdrag" => self.step = Step::Points,
                "overlap" => {
                    self.step = Step::Points;
                    // experiments: PW_OV_PAIR=a,b (0-based), PW_OV_MODE=0|1|2, PW_OV_ZOOM, PW_OV_FILTER=0
                    let env = |k: &str| std::env::var(k).ok();
                    if let Some((a, b)) = env("PW_OV_PAIR").and_then(|v| v.split_once(',').and_then(|(a, b)| Some((a.trim().parse::<usize>().ok()?, b.trim().parse::<usize>().ok()?))))
                        && a < self.photos.len() && b < self.photos.len() {
                            self.pe.a = a;
                            self.pe.b = b;
                        }
                    if let Some(m) = env("PW_OV_MODE").and_then(|v| v.parse().ok()) {
                        self.ov_mode = m;
                    }
                    if let Some(z) = env("PW_OV_ZOOM").and_then(|v| v.parse().ok()) {
                        self.ov_zoom = z;
                    }
                    if env("PW_OV_FILTER").as_deref() == Some("0") {
                        self.ov_filter = false;
                    }
                    if env("PW_OV_TONE").as_deref() == Some("0") {
                        self.ov_tone = false;
                    }
                }
                "cplist" => {
                    self.step = Step::Points;
                    self.show_cp_list = true;
                }
                "align" => self.step = Step::Align,
                "connections" => {
                    self.step = Step::Points;
                    self.show_graph = true;
                    if self.graph_photo.is_none() {
                        self.graph_photo = Some(0);
                    }
                }
                "patchclick" => {
                    self.step = Step::Points;
                    self.pe.tool = PointTool::PatchClick;
                    if self.click.a.is_none() && self.click.result.is_none() {
                        // rough clicks: a real point of the pair, the right one 12 px off
                        let (a, b) = (2.min(self.photos.len() - 2), 3.min(self.photos.len() - 1));
                        self.pe.a = a;
                        self.pe.b = b;
                        let best = self.cps.iter().filter(|c| c.a == a && c.b == b && c.kind == CpKind::Point).min_by(|x, y| x.err.partial_cmp(&y.err).unwrap()).copied();
                        if let Some(c) = best {
                            let (pa, pb) = (self.to_px(a, c.pa), self.to_px(b, c.pb));
                            self.click.a = Some(pa);
                            self.click.b = Some((pb.0 + 12.0, pb.1 - 9.0));
                            self.run_click();
                        }
                    }
                }
                "area" => {
                    self.step = Step::Points;
                    self.pe.tool = PointTool::Area;
                    if self.area.quad[0].is_none() && self.area.result.is_none() {
                        // rectangles round a real point of the pair: the right one drawn a little off and too big
                        let (a, b) = (2.min(self.photos.len() - 2), 3.min(self.photos.len() - 1));
                        self.pe.a = a;
                        self.pe.b = b;
                        self.area_sync_pair();
                        let best = self.cps.iter().filter(|c| c.a == a && c.b == b && c.kind == CpKind::Point).min_by(|x, y| x.err.partial_cmp(&y.err).unwrap()).copied();
                        if let Some(c) = best {
                            let (pa, pb) = (self.to_px(a, c.pa), self.to_px(b, c.pb));
                            // PW_AREA_HALF = half side of the left rectangle in working pixels
                            let half = std::env::var("PW_AREA_HALF").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(90.0);
                            let r0 = ((pa.0 - half, pa.1 - half * 0.7), (pa.0 + half, pa.1 + half * 0.7));
                            let r1 = ((pb.0 - half * 1.1 + 12.0, pb.1 - half * 0.77 - 9.0), (pb.0 + half * 1.1 + 12.0, pb.1 + half * 0.77 - 9.0));
                            self.area.quad[0] = Some(crate::area_match::quad_from_rect(r0));
                            // the right area is a hand-drawn quadrilateral with sloppy corners (the match corrects them)
                            let mut q1 = crate::area_match::quad_from_rect(r1);
                            q1[0] = (q1[0].0 + 10.0, q1[0].1 - 6.0);
                            q1[2] = (q1[2].0 - 8.0, q1[2].1 + 9.0);
                            self.area.quad[1] = Some(q1);
                            self.run_area();
                        }
                    }
                }
                "patches" => self.step = Step::Align,
                "patchdetail" => {
                    self.step = Step::Align;
                    if self.frames > 60 {
                        self.patch_win.open_first_detail(crate::patch_window::ViewMode::Overlay);
                    }
                }
                "export" => self.step = Step::Export,
                "masks" => self.demo_masks(),
                _ => {}
            }
        }
    }

    /// `masks` demo: the mask window with a few strokes and the seam map.
    fn demo_masks(&mut self) {
        use crate::masks::{MaskKind, MaskStroke};
        self.step = Step::Export;
        if self.mk.open || self.photos.len() < 2 {
            return;
        }
        self.mk.open = true;
        self.mk.show_seams = true;
        let sel = 1.min(self.photos.len() - 1);
        self.mk.sel = sel;
        let (w, h) = (self.photos[sel].w as usize, self.photos[sel].h as usize);
        let strokes = [
            MaskStroke { kind: MaskKind::Positive, points: vec![[0.30, 0.25], [0.34, 0.45], [0.38, 0.70], [0.40, 0.85]], radius: 0.03, polygon: false, auto: false },
            MaskStroke { kind: MaskKind::Negative, points: vec![[0.75, 0.30], [0.88, 0.35], [0.90, 0.60], [0.74, 0.65]], radius: 0.0, polygon: true, auto: false },
            MaskStroke { kind: MaskKind::Negative, points: vec![[0.55, 0.20], [0.60, 0.40], [0.58, 0.55]], radius: 0.02, polygon: false, auto: false },
        ];
        for s in strokes {
            self.photos[sel].mask.commit(s, w, h);
        }
        if let Some(o) = self.photos.get_mut(sel.saturating_sub(1)).filter(|_| sel > 0) {
            let (w, h) = (o.w as usize, o.h as usize);
            o.mask.commit(MaskStroke { kind: MaskKind::Negative, points: vec![[0.10, 0.50]], radius: 0.05, polygon: false, auto: false }, w, h);
        }
    }

    /// Take the screenshot once everything has settled, then close the window.
    fn screenshot_drive(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.screenshot.clone() {
            ctx.request_repaint();
            let masks_ready = self.demo.as_deref() != Some("masks") || (self.mk.seam_rx.is_none() && (self.mk.seam_tex.is_some() || self.mk.seam_err.is_some()));
            let settled = masks_ready && !self.busy() && !self.gains_pending() && self.preview_rx.is_none() && self.fusion_rx.is_none() && (!matches!(self.step, Step::Frame | Step::Export) || !self.preview_dirty);
            let ready = if self.demo.is_some() { settled && self.frames > 120 && (self.demo.as_deref() != Some("render") || (self.last_output.is_some() && (std::env::var("PW_OUT2").is_err() || self.second_render_started))) && (self.aligned || self.mode == Mode::Exposure || self.demo.as_deref() == Some("photos")) } else { self.frames >= 120 };
            if ready && !self.shot_requested {
                self.shot_requested = true;
                let slot = self.shot_data.clone();
                ctx.request_screenshot(move |img| {
                    *slot.lock().unwrap() = Some(img);
                });
            }
            let shot = self.shot_data.lock().unwrap().take();
            if let Some(img) = shot {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let [w, h] = img.resolution();
                let bytes: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                if let Err(e) = image::save_buffer(&path, &bytes, w as u32, h as u32, image::ColorType::Rgba8) {
                    eprintln!("screenshot failed: {e}");
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            // experiments with very large exports: PW_DEMO_TIMEOUT=<seconds> raises the limit
            let timeout_s = std::env::var("PW_DEMO_TIMEOUT").ok().and_then(|v| v.parse().ok()).unwrap_or(DEMO_TIMEOUT_S);
            if self.frames > 6000 && demo_clock().elapsed() > std::time::Duration::from_secs(timeout_s) && !self.shot_requested {
                // never hang forever
                self.shot_requested = true;
                let slot = self.shot_data.clone();
                ctx.request_screenshot(move |img| *slot.lock().unwrap() = Some(img));
            }
        }
    }
}
