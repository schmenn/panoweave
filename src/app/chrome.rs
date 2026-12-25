use super::*;

/// Space left and right inside a step of the step bar.
const STEP_PAD: f32 = 12.0;

/// How much text the top row has room for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum TopFit {
    /// everything with its text
    Full,
    /// project buttons as icons, no program name
    Icons,
    /// also the steps as numbers (the current one keeps its name)
    Tight,
}

impl TopFit {
    fn for_width(w: f32) -> Self {
        if w >= 1370.0 {
            Self::Full
        } else if w >= 1080.0 {
            Self::Icons
        } else {
            Self::Tight
        }
    }
}

/// Flat button of the top row: icon and text, or only the icon with the text as tooltip.
fn top_button(ui: &mut egui::Ui, enabled: bool, icon: &str, text: &str, with_text: bool) -> egui::Response {
    let label = if with_text { format!("{icon}  {text}") } else { icon.to_string() };
    ui.add_enabled(enabled, egui::Button::new(RichText::new(label).size(if with_text { 14.5 } else { 17.0 })).fill(Color32::TRANSPARENT).min_size(Vec2::new(BIG_H, BIG_H))).on_hover_text(text)
}

impl PanoApp {
    /// The one row at the top: logo, steps, modes, project buttons and the main action. On a narrow window texts give
    /// way to icons with a tooltip (see `TopFit`), so nothing ever lies on top of something else.
    pub(super) fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(ISLAND_GAP, ISLAND_GAP)))
            .show(ui, |ui| {
                let fit = TopFit::for_width(ui.available_width());
                ui.horizontal(|ui| {
                    // the full height from the start, so the small logo is centred like the rest
                    ui.set_min_height(BIG_H);
                    ui.add_space(4.0);
                    let logo = self.logo_tex.get_or_insert_with(|| ui.ctx().load_texture("logo", logo_image(), egui::TextureOptions::LINEAR)).id();
                    ui.add(egui::Image::new((logo, Vec2::splat(26.0))));
                    if fit == TopFit::Full {
                        ui.label(RichText::new("PanoWeave").size(17.0).strong().color(Color32::WHITE));
                        ui.add_space(6.0);
                    }
                    match self.mode {
                        Mode::Panorama => self.step_bar(ui, fit),
                        Mode::Exposure => {
                            if ui.add(egui::Button::new(format!("{IC_PREVIOUS}  Back to the panorama")).min_size(Vec2::new(0.0, BIG_H))).clicked() {
                                self.mode = Mode::Panorama;
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.top_actions(ui, fit));
                });
            });
    }

    /// Right end of the top row, from right to left.
    fn top_actions(&mut self, ui: &mut egui::Ui, fit: TopFit) {
        let texts = fit == TopFit::Full;
        if self.mode == Mode::Panorama {
            let can = self.photos.len() >= 2 && !self.busy();
            let text = if fit == TopFit::Tight { format!("{IC_AUTO}  Create") } else { format!("{IC_AUTO}  Create panorama") };
            if primary_button(ui, text, can).on_hover_text("Create panorama: find points, align, choose projection and crop – all in one go.").clicked() {
                self.create_auto();
            }
        }
        if top_button(ui, true, IC_HELP, "Help", false).clicked() {
            self.show_help = !self.show_help;
        }
        if self.mode == Mode::Panorama {
            let (has, free) = (!self.photos.is_empty(), !self.busy());
            if top_button(ui, has && free, IC_SAVE, "Save project", texts).clicked() {
                let start = self.project_path.clone();
                let mut d = rfd::FileDialog::new().add_filter("PanoWeave project", &["pwproj"]).set_file_name("panorama.pwproj");
                if let Some(s) = start.as_ref().and_then(|p| p.parent()) {
                    d = d.set_directory(s);
                }
                if let Some(p) = d.save_file() {
                    self.save_project(p);
                }
            }
            if top_button(ui, free, IC_OPEN, "Open project", texts).clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter("PanoWeave project", &["pwproj"]).pick_file() {
                    self.open_project(&p);
                }
            if top_button(ui, has && free, IC_NEW, "New", texts).clicked() {
                self.clear_all();
                self.set_status("Started a new panorama.", MUTED);
            }
            if top_button(ui, true, IC_EXPOSURE, "Exposure blend", fit != TopFit::Tight).clicked() {
                self.mode = Mode::Exposure;
            }
        }
    }

    pub(super) fn step_done(&self, s: Step) -> bool {
        match s {
            Step::Photos => self.photos.len() >= 2,
            Step::Points => self.matched && !self.cps.is_empty(),
            Step::Align => self.aligned && !self.needs_align,
            Step::Frame => self.aligned && self.view.crop != [0.0, 1.0, 0.0, 1.0],
            Step::Export => self.last_output.is_some(),
        }
    }

    /// The five steps as one strip; on a tight window only the current step shows its name.
    fn step_bar(&mut self, ui: &mut egui::Ui, fit: TopFit) {
        egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(RADIUS_STRIP)).inner_margin(egui::Margin::same(STRIP_PAD)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (k, s) in Step::ALL.iter().enumerate() {
                    let sel = self.step == *s;
                    let done = self.step_done(*s);
                    let mark = if done { IC_ACCEPT.to_string() } else { (k + 1).to_string() };
                    let mark = ui.painter().layout_no_wrap(mark, FontId::proportional(13.0), if done { GOOD } else if sel { ACCENT } else { MUTED });
                    let name = (sel || fit != TopFit::Tight).then(|| ui.painter().layout_no_wrap(s.title().to_string(), FontId::proportional(14.5), if sel { Color32::WHITE } else { TEXT }));
                    let w = 2.0 * STEP_PAD + mark.size().x + name.as_ref().map_or(0.0, |n| GAP + n.size().x);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, BIG_H - 4.0), Sense::click());
                    let p = ui.painter();
                    if sel || resp.hovered() {
                        p.rect_filled(rect, f32::from(RADIUS), if sel { ACCENT_DARK } else { WIDGET });
                    }
                    let x = rect.left() + STEP_PAD;
                    let name_x = x + mark.size().x + GAP;
                    p.galley(Pos2::new(x, rect.center().y - 0.5 * mark.size().y), mark, TEXT);
                    if let Some(n) = name {
                        p.galley(Pos2::new(name_x, rect.center().y - 0.5 * n.size().y), n, TEXT);
                    }
                    if resp.on_hover_text(s.title()).clicked() {
                        self.step = *s;
                    }
                }
            });
        });
    }

    pub(super) fn status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(14, 6)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(job) = &self.job {
                        let (v, s) = job.progress.lock().map(|g| g.clone()).unwrap_or((0.0, String::new()));
                        ui.add(egui::Spinner::new());
                        ui.label(RichText::new(&s).color(Color32::WHITE));
                        ui.add(egui::ProgressBar::new(v).desired_width(260.0).show_percentage());
                        ui.label(RichText::new(format!("{:.1} s", job.started.elapsed().as_secs_f32())).color(MUTED));
                        let stopping = job.cancel.load(Ordering::Relaxed);
                        if ui.add_enabled(!stopping, egui::Button::new(if stopping { "Stopping…" } else { "Cancel" })).clicked() {
                            // the render job watches its own flag, everything else the global one
                            job.cancel.store(true, Ordering::Relaxed);
                            engine::CANCEL.store(true, Ordering::Relaxed);
                        }
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
                    } else {
                        ui.label(RichText::new(&self.status).color(self.status_color));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.mode == Mode::Panorama {
                            ui.label(
                                RichText::new(format!(
                                    "{} photos · {} points · {} lens{}",
                                    self.photos.len(),
                                    self.cps.len(),
                                    self.lenses.len(),
                                    if self.lenses.len() == 1 { "" } else { "es" }
                                ))
                                .color(MUTED),
                            );
                        }
                    });
                });
            });
    }
}
