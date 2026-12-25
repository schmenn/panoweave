//! The right side of the point editor: everything that is set or done with buttons, in groups. It can be folded away
//! so the two photos get the width; the program remembers that, separately for wide and for narrow windows.

use super::*;

/// Below this window width the photo list makes room while the right side is open, and the side starts folded.
const NARROW: f32 = 1100.0;

impl PanoApp {
    fn side_key(ctx: &egui::Context) -> (&'static str, bool) {
        let wide = ctx.content_rect().width() >= NARROW;
        (if wide { "points_side_wide" } else { "points_side_narrow" }, wide)
    }

    /// Is the right side on screen? (only in the point editor, and only with two photos)
    pub(super) fn points_side_open(&mut self, ctx: &egui::Context) -> bool {
        let (key, wide) = Self::side_key(ctx);
        self.step == Step::Points && self.photos.len() >= 2 && self.vp.flag(key, wide)
    }

    /// In a narrow window the photo list and the right side do not fit next to the photos: the side goes first.
    pub(super) fn photo_list_fits(&mut self, ctx: &egui::Context) -> bool {
        Self::side_key(ctx).1 || !self.points_side_open(ctx)
    }

    /// The button that folds the right side away and brings it back.
    pub(super) fn points_side_button(&mut self, ui: &mut egui::Ui) {
        let open = self.points_side_open(ui.ctx());
        let tip = if open { "Hide the settings on the right (more room for the photos)" } else { "Show the settings: find points, this pair, selected points, clean up" };
        if ui.add(egui::Button::selectable(open, IC_SIDE)).on_hover_text(tip).clicked() {
            let (key, _) = Self::side_key(ui.ctx());
            self.vp.set_flag(key, !open);
        }
    }

    pub(super) fn points_side(&mut self, ui: &mut egui::Ui) {
        self.points_sync_pair();
        let (a, b) = (self.pe.a, self.pe.b);
        egui::Panel::right("points_side").resizable(false).exact_size(SIDE_W).show_separator_line(false).frame(island(ISLAND_GAP)).show(ui, |ui| {
            let foot = ROW_H + 2.0 * GAP_Y;
            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height((ui.available_height() - foot).max(60.0)).show(ui, |ui| {
                self.side_all_photos(ui);
                self.side_pair(ui, a, b);
                self.side_selected(ui);
                self.side_matching(ui);
                self.side_clean_up(ui);
            });
            ui.add_space(GAP_Y);
            ui.horizontal(|ui| {
                if ui.button("Connections").on_hover_text("Which photos are joined by points, which overlapping pairs have too few").clicked() {
                    self.show_graph = !self.show_graph;
                }
                if ui.button("All points").on_hover_text("List of all control points, sortable by accuracy (F3)").clicked() {
                    self.show_cp_list = !self.show_cp_list;
                }
            });
        });
    }

    fn side_all_photos(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("All photos").small().color(MUTED));
        let free = !self.busy();
        let tip = "Searches all pairs. Automatic points are replaced; points placed by hand and protected points stay.";
        let clicked = ui
            .vertical_centered_justified(|ui| {
                // the filled button is the next thing to do; once there are points, searching again is not
                if self.matched {
                    ui.add_enabled(free, egui::Button::new(format!("{IC_FIND}  Find points again"))).on_hover_text(tip).clicked()
                } else {
                    primary_button(ui, format!("{IC_FIND}  Find points"), free).on_hover_text(tip).clicked()
                }
            })
            .inner;
        if clicked {
            self.run_match(false);
        }
        setting_row(ui, "Detail", "How many features per photo are looked at. Thorough is slower and helps with little texture.", |ui| {
            egui::ComboBox::from_id_salt("density")
                .selected_text(match self.match_settings.points_per_photo {
                    0..=2000 => "Fast",
                    2001..=4000 => "Balanced",
                    _ => "Thorough",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.match_settings.points_per_photo, 1500, "Fast");
                    ui.selectable_value(&mut self.match_settings.points_per_photo, 3500, "Balanced");
                    ui.selectable_value(&mut self.match_settings.points_per_photo, 8000, "Thorough (difficult scenes)");
                });
        });
        setting_row(ui, "Points per pair", "How many points are kept per pair of photos.", |ui| {
            ui.add(egui::DragValue::new(&mut self.match_settings.points_per_pair).range(8..=300));
        });
        setting_row(ui, "Ignore sky & clouds", "Clouds move between shots, so points on them pull the photos apart. Turn off only if the sky is the only overlap.", |ui| {
            switch(ui, &mut self.match_settings.ignore_sky);
        });
        setting_row(ui, "Hint at nearby objects", "Checks whether many consistent matches do not fit the rest of a pair (a nearer object, parallax) and says so in step 3. Nothing is changed. Off = no extra work.", |ui| {
            switch(ui, &mut self.match_settings.parallax_hint.enabled);
        });
        if let Some((k, d, m, pairs)) = self.last_match {
            ui.label(RichText::new(format!("last run: {k} features, {pairs} pairs, {}", fmt_ms(d + m))).small().color(MUTED));
        }
    }

    fn side_pair(&mut self, ui: &mut egui::Ui, a: usize, b: usize) {
        let (count, _, _) = self.pair_stats(a, b);
        group_title(ui, &format!("This pair · {} and {}", a + 1, b + 1));
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!self.busy(), egui::Button::new(if count == 0 { "Find points" } else { "Find more" }))
                .on_hover_text("Searches only this pair. Without points it works fully automatically (also for photos with different zoom). With your points it starts from them and fills the overlap.")
                .clicked()
            {
                self.run_pair_points();
            }
            if ui.button("Check overlap").on_hover_text("Lay the two photos over each other: blend, difference, checkerboard, shift arrows").clicked() {
                self.show_overlap = !self.show_overlap;
            }
            if ui.button("Swap sides").on_hover_text("Left photo to the right and the other way round").clicked() {
                self.pe.a = b;
                self.pe.b = a;
                self.pe.views.swap(0, 1);
                self.pe.pending = None;
            }
            if ui.add_enabled(count > 0, egui::Button::new("Delete all")).on_hover_text("Deletes all points of this pair (one undo step). Protected points stay.").clicked() {
                self.delete_pair_points(a, b);
            }
        });
    }

    fn delete_pair_points(&mut self, a: usize, b: usize) {
        let n = self.cps.iter().filter(|c| !c.locked && ((c.a == a && c.b == b) || (c.a == b && c.b == a))).count();
        let mut kept = 0;
        self.edit_cps(&format!("deleting {n} points of photos {}/{}", a + 1, b + 1), |s| {
            kept = crate::align::remove_unprotected(&mut s.cps, |c| (c.a == a && c.b == b) || (c.a == b && c.b == a));
        });
        self.pe.selected = None;
        if kept > 0 {
            self.set_status(format!("Deleted {n} points.{}", crate::align::protected_note(kept)), MUTED);
        }
    }

    fn side_selected(&mut self, ui: &mut egui::Ui) {
        let n = self.selection_indices().len();
        group_title(ui, &if n == 0 { "Selected points · none".to_string() } else { format!("Selected points · {n}") });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(n > 0 && !self.busy(), egui::Button::new("Snap"))
                .on_hover_text("Refine the selected points like after dragging one: the right photo's side is searched again (match >= 80 %), the left one stays. Protected points are skipped. Runs in the background, one undo step.")
                .clicked()
            {
                self.snap_selected();
            }
            let locked = self.pe.selected.and_then(|k| self.cps.get(k)).map(|c| c.locked);
            if ui
                .add_enabled(locked.is_some(), egui::Button::selectable(locked == Some(true), format!("{IC_LOCKED}  Protect")).frame_when_inactive(true))
                .on_hover_text("Protect the selected point (L): no bulk action deletes or changes it, and it can't be deleted or moved until unlocked.")
                .clicked()
            {
                self.toggle_lock_selected();
            }
            if ui.add_enabled(n > 0, egui::Button::new("Delete")).on_hover_text("Deletes the selected points (Delete key). Shift/Ctrl+click adds points to the selection. Protected points are never deleted.").clicked() {
                self.delete_selected();
            }
        });
    }

    fn side_matching(&mut self, ui: &mut egui::Ui) {
        group_title(ui, "Placing points");
        setting_row(ui, "Match window", "Size of the patch around a point that is compared between the two photos (red frame).", |ui| {
            if ui.add(egui::DragValue::new(&mut self.tpl_size).range(7..=81).speed(0.5).suffix(" px")).changed() {
                self.tpl_size |= 1;
            }
        });
        setting_row(ui, "Search area", "How far around a clicked spot the matching spot is searched (dashed frame), in % of the photo width, at most 500 px.", |ui| {
            ui.add(egui::DragValue::new(&mut self.search_pct).range(1.0..=50.0).speed(0.2).suffix(" %"));
        });
    }

    fn side_clean_up(&mut self, ui: &mut egui::Ui) {
        group_title(ui, "Clean up");
        ui.add_enabled_ui(self.aligned, |ui| {
            setting_row(ui, "Error above", "Removes the points whose alignment error is larger (needs an alignment). Protected points stay.", |ui| {
                if ui.button("Remove").clicked() {
                    self.remove_bad_points();
                }
                ui.add(egui::DragValue::new(&mut self.err_threshold).range(0.5..=100.0).speed(0.1).suffix(" px"));
            });
        });
        setting_row(ui, "Find points on sky", SKY_TIP, |ui| {
            switch(ui, &mut self.sky_cfg.enabled);
        });
        if self.sky_cfg.enabled {
            ui.horizontal_wrapped(|ui| self.sky_body(ui, false));
        }
        self.foliage_ui(ui);
    }

    fn remove_bad_points(&mut self) {
        let before = self.cps.len();
        let t = self.err_threshold;
        let n = self.cps.iter().filter(|c| c.err > t && !c.locked).count();
        let mut kept = 0;
        self.edit_cps(&format!("cleaning up {n} points"), |s| kept = crate::align::remove_unprotected(&mut s.cps, |c| c.err > t));
        self.pe.selected = None;
        let removed = before - self.cps.len();
        self.set_status(format!("Removed {removed} points.{} Re-align in step 3 to update.", crate::align::protected_note(kept)), MUTED);
    }
}

/// Small heading of a group of settings.
fn group_title(ui: &mut egui::Ui, text: &str) {
    ui.add_space(GAP);
    ui.label(RichText::new(text).small().color(MUTED));
}

pub(super) const SKY_TIP: &str = "Marks points whose surroundings are sky or cloud in either photo (clouds move between shots). Nothing is changed until you press Remove.";
