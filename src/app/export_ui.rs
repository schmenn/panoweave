//! Step 5 on screen: the preview in the middle, the settings in rows on the right, one button at the bottom.

use super::*;

/// Width of the settings of the export step (with its gaps) in a wide and in a narrow window.
const EXPORT_SIDE_W: f32 = 412.0;
const EXPORT_SIDE_NARROW_W: f32 = 352.0;
/// Below this window width the settings are narrower, below the second one the photo list makes room.
const NARROW: f32 = 1200.0;
const VERY_NARROW: f32 = 1100.0;
const SLIDER_W: f32 = 120.0;

impl PanoApp {
    pub(super) fn export_side_open(&self) -> bool {
        self.step == Step::Export && self.aligned
    }

    /// Is there room for the photo list beside preview and settings?
    pub(super) fn export_list_fits(&self, ctx: &egui::Context) -> bool {
        !self.export_side_open() || ctx.content_rect().width() >= VERY_NARROW
    }

    // ----- the middle: preview -----
    pub(super) fn ui_export(&mut self, ui: &mut egui::Ui) {
        if !self.aligned {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("The export needs aligned photos.").size(16.0).color(MUTED));
                ui.add_space(8.0);
                if primary_button(ui, format!("{IC_AUTO}  Create panorama"), self.photos.len() >= 2 && !self.busy()).clicked() {
                    self.create_auto();
                }
            });
            return;
        }
        let (w, h) = self.export_size();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Preview").strong().size(16.0));
            ui.label(RichText::new(format!("{w} × {h} px · {:.1} megapixels", w as f64 * h as f64 / 1e6)).small().color(MUTED));
        });
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::hover());
        painter.rect_filled(resp.rect, f32::from(RADIUS_CANVAS), BG);
        let c = self.view.crop;
        if let Some(t) = &self.preview_tex {
            let aspect = self.view.aspect() as f32 * ((c[1] - c[0]) / (c[3] - c[2])) as f32;
            let room = resp.rect.shrink(10.0);
            let pw = room.width().min(room.height() * aspect).max(1.0);
            let r = Rect::from_center_size(room.center(), Vec2::new(pw, pw / aspect));
            painter.rect_filled(r, f32::from(RADIUS_CANVAS), CANVAS);
            painter.image(t.id(), r, Rect::from_min_max(Pos2::new(c[0] as f32, c[2] as f32), Pos2::new(c[1] as f32, c[3] as f32)), Color32::WHITE);
        } else {
            painter.text(resp.rect.center(), Align2::CENTER_CENTER, "The preview is being made…", FontId::proportional(14.5), MUTED);
        }
        // the settings on the right change the picture: show it with the new ones
        if self.preview_dirty || self.preview_tex.is_none() {
            self.request_preview(1400, false);
        }
    }

    // ----- the right side: settings -----
    pub(super) fn export_side(&mut self, ui: &mut egui::Ui) {
        if self.out_path.is_empty() {
            self.out_path = self.default_out_path("panorama", self.out_format.ext());
        }
        let wide = ui.ctx().content_rect().width() >= NARROW;
        let w = if wide { EXPORT_SIDE_W } else { EXPORT_SIDE_NARROW_W };
        egui::Panel::right("export_side").resizable(false).exact_size(w).show_separator_line(false).frame(island(ISLAND_GAP)).show(ui, |ui| {
            egui::Panel::bottom("export_foot").resizable(false).show_separator_line(false).frame(egui::Frame::NONE).show(ui, |ui| self.export_foot(ui));
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
                side_scroll(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    ui.label(RichText::new("Size").small().color(MUTED));
                    self.export_size_rows(ui);
                    group_title(ui, "File");
                    self.export_file_rows(ui);
                    group_title(ui, "Blending");
                    self.export_blend_rows(ui);
                });
            });
        });
    }

    fn export_size_rows(&mut self, ui: &mut egui::Ui) {
        let full = self.natural_width();
        let help = format!("Full detail is {full:.0} px wide");
        if self.export_opts.width_mode() {
            option_row(ui, "Width", &help, "Width of the file in pixels.", 90.0, |ui| {
                ui.add(egui::DragValue::new(&mut self.export_opts.target_width).range(MIN_TARGET_WIDTH..=MAX_TARGET_WIDTH).suffix(" px"));
            });
            if self.export_opts.target_width as f64 > full * 1.001 {
                note(ui, format!("The photos only hold about {full:.0} px in this width - a larger file is just enlarged."), WARN);
            }
        } else {
            option_row(ui, "Detail", &help, "Size of the file in percent of full detail (the size at which the photos keep all their pixels).", SLIDER_W + 70.0, |ui| {
                ui.add(egui::DragValue::new(&mut self.out_scale).range(5.0..=100.0).speed(0.5).max_decimals(0).suffix(" %"));
                ui.spacing_mut().slider_width = SLIDER_W;
                ui.add(egui::Slider::new(&mut self.out_scale, 5.0..=100.0).show_value(false).trailing_fill(true));
            });
        }
        option_row(ui, "More size options", "Width in pixels, 16-bit TIFF", "Off: size from the slider, 8 bits per colour channel.", SWITCH.x, |ui| {
            switch(ui, &mut self.export_opts.enabled);
        });
        if self.export_opts.enabled {
            option_row(ui, "Size as", "", "Percent of full detail, or a width in pixels.", 150.0, |ui| {
                segments(ui, &mut self.export_opts.size_mode, &[(SizeMode::Percent, "Percent"), (SizeMode::Width, "Pixels")]);
            });
        }
        let (w, h) = self.export_size();
        if w as f64 * h as f64 > 500e6 {
            note(ui, "Very large – this takes a while and needs a lot of disk space.", WARN);
        }
    }

    fn export_file_rows(&mut self, ui: &mut egui::Ui) {
        let help = if self.out_format == OutFormat::Jpeg { "" } else { "Keeps the area outside transparent" };
        option_row(ui, "Format", help, "JPEG is small and opens everywhere. PNG and TIFF lose nothing and keep the area outside the panorama transparent.", 170.0, |ui| {
            if segments(ui, &mut self.out_format, &[(OutFormat::Jpeg, "JPEG"), (OutFormat::Png, "PNG"), (OutFormat::Tiff, "TIFF")]) {
                self.out_path = PathBuf::from(&self.out_path).with_extension(self.out_format.ext()).to_string_lossy().to_string();
            }
        });
        if self.out_format == OutFormat::Jpeg {
            option_row(ui, "Quality", "", "JPEG quality: higher = larger file.", SLIDER_W + 60.0, |ui| {
                ui.add(egui::DragValue::new(&mut self.jpeg_quality).range(50..=100));
                ui.spacing_mut().slider_width = SLIDER_W;
                ui.add(egui::Slider::new(&mut self.jpeg_quality, 50..=100).show_value(false).trailing_fill(true));
            });
        }
        if self.export_opts.enabled && self.out_format == OutFormat::Tiff {
            option_row(ui, "16 bits per colour channel", "Much larger file", "", SWITCH.x, |ui| {
                switch(ui, &mut self.export_opts.tiff_16bit);
            });
        }
        // the name that is really used: the extension follows the format
        let target = self.target_path();
        option_row(ui, "Save as", &target.display().to_string(), "Folder and name of the file. The extension follows the format.", 80.0, |ui| {
            if ui.button("Choose…").clicked() {
                self.choose_out_path(&target);
            }
        });
        if target.exists() && self.last_output.as_deref() != Some(target.as_path()) {
            note(ui, "This file already exists and will be replaced.", WARN);
        }
    }

    fn choose_out_path(&mut self, now: &Path) {
        let name = now.file_name().map_or_else(|| format!("panorama.{}", self.out_format.ext()), |n| n.to_string_lossy().into_owned());
        let mut d = rfd::FileDialog::new().add_filter(self.out_format.name(), &[self.out_format.ext()]).set_file_name(name);
        if let Some(dir) = now.parent().filter(|p| p.is_dir()) {
            d = d.set_directory(dir);
        }
        if let Some(p) = d.save_file() {
            self.out_path = p.to_string_lossy().to_string();
        }
    }

    fn export_blend_rows(&mut self, ui: &mut egui::Ui) {
        let help = if self.blend == Blend::Smooth { "Hides seams at every detail level" } else { "Faster, can show ghosts of moving things" };
        option_row(ui, "Seams", help, "Smooth is recommended: it blends every detail level separately.", 160.0, |ui| {
            segments(ui, &mut self.blend, &[(Blend::Smooth, "Smooth"), (Blend::Feather, "Soft fade")]);
        });
        let mut new_gains = false;
        option_row(ui, "Match brightness and colour", "", "One correction per photo, so neighbours have the same brightness and colour.", SWITCH.x, |ui| {
            if switch(ui, &mut self.match_brightness).changed() {
                self.preview_dirty = true;
            }
        });
        ui.add_enabled_ui(self.match_brightness, |ui| {
            option_row(
                ui,
                "Smooth correction across each photo",
                "",
                "Corrects brightness gradients, vignetting and automatic exposure inside the photos, so that no photo shows up as a lighter or darker rectangle (for example in the sky).",
                SWITCH.x,
                |ui| new_gains |= switch(ui, &mut self.gainmap_cfg.enabled).changed(),
            );
            option_row(
                ui,
                "Lens correction",
                "Response curve and vignetting per lens",
                "Solves one tone curve (per colour) and one vignetting profile for every lens, from all photos taken with it. Helps when photos of two lenses or cameras differ in colour and contrast, or when the photo corners are darker.",
                SWITCH.x,
                |ui| new_gains |= switch(ui, &mut self.lens_cfg.enabled).changed(),
            );
        });
        if new_gains {
            self.update_gains();
            self.preview_dirty = true;
        }
        option_row(ui, "Seam transition", "", "How wide the photos are blended into each other. Automatic = wide.", 130.0, |ui| {
            egui::ComboBox::from_id_salt("blend_levels")
                .selected_text(if self.blend_levels == 0 { "Automatic".to_string() } else { format!("≈ {} px", 1usize << self.blend_levels) })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.blend_levels, 0, "Automatic (wide)");
                    for l in 2..=7usize {
                        ui.selectable_value(&mut self.blend_levels, l, format!("≈ {} px ({l} detail levels)", 1usize << l));
                    }
                });
        });
        option_row(ui, "Sharper resampling", "Bicubic instead of bilinear", "", SWITCH.x, |ui| {
            switch(ui, &mut self.cubic_interp);
        });
        option_row(
            ui,
            "Prefer the sharpest photo",
            "Where photos overlap",
            "Where photos lie on top of each other, the one with the most real detail (zoomed in or higher resolution) is used. Off: seams in the middle of the overlaps.",
            SWITCH.x,
            |ui| {
                if switch(ui, &mut self.prefer_detail).changed() {
                    self.preview_dirty = true;
                }
            },
        );
        ui.add_enabled_ui(self.blend == Blend::Smooth, |ui| {
            option_row(
                ui,
                "Smart seams",
                "Around poles, lamps and people, a bit slower",
                "The seams are searched so that they run where the photos agree, so a close object that two photos see from different sides is not cut in two. The export takes some seconds longer. Off: the photo with the most detail wins where photos overlap. Only for smooth seams.",
                SWITCH.x,
                |ui| {
                    switch(ui, &mut self.export_opts.smart_seams);
                },
            );
        });
        self.mask_row(ui);
        if let Some(n) = self.mask_hole_note() {
            note(ui, format!("{IC_WARN}  {n}"), WARN);
        }
    }

    /// Always in sight: what the export needs, the button, and the finished file.
    fn export_foot(&mut self, ui: &mut egui::Ui) {
        ui.add_space(GAP);
        let shown = self.free_shown(ui.input(|i| i.time));
        let gb = crate::sysmem::gb;
        let mut needs = Vec::new();
        let mut detail = String::new();
        match self.strip_estimate(shown.memory) {
            Some(Ok(f)) => {
                needs.push(format!("about {:.1} GB memory", gb(f.plan.peak_bytes)));
                detail = if f.plan.count == 1 { "Made in one piece.".to_string() } else { format!("Made in {} strips. The picture is the same whatever the memory.", f.plan.count) };
                if let Some(m) = shown.memory {
                    detail += &format!(" {:.1} GB memory are free.", gb(m));
                }
                if f.levels < f.levels_wanted {
                    note(
                        ui,
                        format!(
                            "Not enough free memory for {} blend levels at this size: {} are used (the blending zones get narrower, the seams stay where they are). Choose a smaller size or close other programs for the full quality.",
                            f.levels_wanted, f.levels
                        ),
                        WARN,
                    );
                }
            }
            Some(Err(e)) => note(ui, e, BAD),
            None => {}
        }
        let bytes = self.file_estimate();
        match shown.disk {
            Some(d) if bytes > d => note(ui, format!("The file needs up to {:.1} GB, only {:.1} GB are free on the drive.", gb(bytes), gb(d)), BAD),
            Some(d) => {
                needs.push(format!("up to {:.1} GB on the drive", gb(bytes)));
                detail += &format!(" {:.1} GB are free on the drive.", gb(d));
            }
            None => {}
        }
        if !needs.is_empty() {
            ui.label(RichText::new(format!("Needs {}.", needs.join(" and "))).small().color(MUTED)).on_hover_text(detail.trim());
        }
        let wait = self.gains_pending();
        let ready = !self.busy() && !wait;
        let r = ui.vertical_centered_justified(|ui| primary_button(ui, "Export panorama", ready)).inner;
        let r = if wait { r.on_disabled_hover_text("Brightness matching is being worked out – a moment.") } else { r };
        if r.clicked() {
            self.run_render();
        }
        if let Some(p) = self.last_output.clone() {
            let name = p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Show in folder").clicked()
                        && let Some(d) = p.parent()
                        && let Err(e) = open::that(d)
                    {
                        self.set_status(format!("Could not open the folder: {e}"), BAD);
                    }
                    if ui.button("Open").clicked()
                        && let Err(e) = open::that(&p)
                    {
                        self.set_status(format!("Could not open the picture: {e}"), BAD);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(format!("{IC_ACCEPT}  Saved: {name}")).color(GOOD)).truncate()).on_hover_text(p.display().to_string());
                    });
                });
            });
        }
    }
}

/// A small remark under a row.
fn note(ui: &mut egui::Ui, text: impl Into<String>, col: Color32) {
    ui.label(RichText::new(text).small().color(col));
}
