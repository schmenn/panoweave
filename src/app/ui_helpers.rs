use super::*;

pub(super) fn setup_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = Vec2::new(GAP, GAP_Y);
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        s.spacing.interact_size.y = ROW_H;
        s.spacing.icon_width = 16.0;
        let v = &mut s.visuals;
        v.panel_fill = PANEL;
        v.window_fill = CARD;
        v.extreme_bg_color = BG;
        v.faint_bg_color = FAINT;
        v.selection.bg_fill = ACCENT_DARK;
        // text on a selected item and on the progress bar: white on the dark accent (light violet was hard to read)
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = ACCENT;
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(RADIUS);
        }
        v.handle_shape = egui::style::HandleShape::Circle;
        v.menu_corner_radius = CornerRadius::same(RADIUS_ISLAND);
        v.widgets.inactive.weak_bg_fill = WIDGET;
        v.widgets.hovered.weak_bg_fill = WIDGET_HOVER;
        v.widgets.active.weak_bg_fill = ACCENT_DARK;
        // no frame lines on buttons, also not under the mouse or while pressed: the fill shows the state
        // (egui draws grey / white ones by default, so some buttons looked framed and others not)
        for w in [&mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.bg_stroke = Stroke::NONE;
        }
        v.window_corner_radius = CornerRadius::same(RADIUS_ISLAND);
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.5));
        s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.5));
        s.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(21.0));
        s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.0));
    });
}

pub(super) fn color_image(img: &RgbImage) -> egui::ColorImage {
    egui::ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw())
}

pub(super) fn primary_button(ui: &mut egui::Ui, text: impl Into<String>, enabled: bool) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(Color32::WHITE).strong().size(BIG_FONT))
            .fill(ACCENT_DARK)
            .min_size(Vec2::new(0.0, BIG_H)),
    )
}

impl PanoApp {
    /// Warning when red masks leave part of the panorama without any photo, or `None`.
    pub(super) fn mask_hole_note(&self) -> Option<String> {
        (self.mask_hole_share > 0.0).then(|| {
            let pct = self.mask_hole_share * 100.0;
            let size = if pct < 0.1 { "less than 0.1 %".to_string() } else { format!("about {pct:.1} %") };
            format!("Masks leave a hole ({size} of the picture): there every photo is masked red, so it stays empty – transparent in PNG and TIFF, black in JPEG. Remove a red mask there or keep a photo that covers it.")
        })
    }
}

/// Name of a photo without the file ending.
pub(super) fn short_name(name: &str) -> &str {
    Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or(name)
}

/// A setting on one line: title left, control right.
pub(super) fn setting_row(ui: &mut egui::Ui, title: &str, tip: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).color(TEXT)).on_hover_text(tip);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

/// A setting with an explanation: title and small text left, control right in the middle of the row. `reserve` = width
/// kept for the control. Without `help` it is an ordinary row.
pub(super) fn option_row(ui: &mut egui::Ui, title: &str, help: &str, tip: &str, reserve: f32, control: impl FnOnce(&mut egui::Ui)) {
    let full = ui.available_width();
    let text_w = (full - reserve - GAP).max(60.0);
    let col = if ui.is_enabled() { TEXT } else { MUTED };
    let title = ui.painter().layout(title.to_string(), FontId::proportional(14.5), col, text_w);
    let help = (!help.is_empty()).then(|| ui.painter().layout(help.to_string(), FontId::proportional(12.0), MUTED, text_w));
    let text_h = title.size().y + help.as_ref().map_or(0.0, |h| h.size().y + 1.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(full, text_h.max(ROW_H)), Sense::hover());
    let mut y = rect.center().y - 0.5 * text_h;
    let title_h = title.size().y;
    ui.painter().galley(Pos2::new(rect.left(), y), title, col);
    y += title_h + 1.0;
    if let Some(h) = help {
        ui.painter().galley(Pos2::new(rect.left(), y), h, MUTED);
    }
    if !tip.is_empty() {
        let text = Rect::from_min_size(rect.min, Vec2::new(text_w, rect.height()));
        ui.interact(text, resp.id.with("tip"), Sense::hover()).on_hover_text(tip);
    }
    let mut right = ui.new_child(egui::UiBuilder::new().id_salt(resp.id).max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
    control(&mut right);
}

/// A choice between a few things, side by side in one strip. Returns true when it changed.
pub(super) fn segments<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, items: &[(T, &str)]) -> bool {
    let mut changed = false;
    egui::Frame::new().fill(BG).corner_radius(CornerRadius::same(RADIUS_STRIP)).inner_margin(egui::Margin::same(STRIP_PAD)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = f32::from(STRIP_PAD);
        // in a row that fills from the right the last one comes first
        let from_right = ui.layout().prefer_right_to_left();
        for k in 0..items.len() {
            let (v, text) = items[if from_right { items.len() - 1 - k } else { k }];
            if ui.add(egui::Button::selectable(*value == v, text)).clicked() && *value != v {
                *value = v;
                changed = true;
            }
        }
    });
    changed
}

/// Small heading of a group of settings.
pub(super) fn group_title(ui: &mut egui::Ui, text: &str) {
    ui.add_space(GAP);
    ui.label(RichText::new(text).small().color(MUTED));
}

/// Scrolls the settings of a side when they do not fit; the bar gets its own place beside the controls.
pub(super) fn side_scroll(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.spacing_mut().scroll.floating_allocated_width = GAP;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, add);
}

/// On/off switch for a setting that works at once.
pub(super) fn switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(SWITCH, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, ""));
    let t = ui.ctx().animate_bool(resp.id, *on);
    let half = 0.5 * rect.height();
    let fill = if *on { ACCENT_MID } else if resp.hovered() { BORDER_STRONG } else { WIDGET_HOVER };
    ui.painter().rect_filled(rect, half, fill);
    let x = egui::lerp(rect.left() + half..=rect.right() - half, t);
    ui.painter().circle_filled(Pos2::new(x, rect.center().y), half - f32::from(STRIP_PAD), Color32::WHITE);
    resp
}

/// Part of a picture of size `img` that fills `area` completely without distortion (the middle; the rest is cut off).
pub(super) fn cover_uv(img: Vec2, area: Vec2) -> Rect {
    let (ri, ra) = (img.x / img.y.max(1.0), area.x / area.y.max(1.0));
    let part = if ri > ra { Vec2::new(ra / ri, 1.0) } else { Vec2::new(1.0, ri / ra) };
    Rect::from_center_size(Pos2::new(0.5, 0.5), part)
}

/// How many tiles of width `tile` fit next to each other into `avail` with `gap` between them (at least one).
pub(super) fn tiles_per_row(avail: f32, tile: f32, gap: f32) -> usize {
    (((avail + gap) / (tile + gap)).floor() as usize).max(1)
}

/// Frame of an island: a panel that lies on the window background with a gap around it. `right` = gap on its right
/// side (0 when another island follows there, which brings its own gap).
pub(super) fn island(right: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(CornerRadius::same(RADIUS_ISLAND))
        .inner_margin(egui::Margin::same(ISLAND_MARGIN))
        .outer_margin(egui::Margin { left: ISLAND_GAP, right, top: 0, bottom: 0 })
}

pub(super) fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::same(CARD_MARGIN))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub(super) fn err_color(e: f64) -> Color32 {
    if e < 2.0 {
        GOOD
    } else if e < 5.0 {
        WARN
    } else {
        BAD
    }
}

pub(super) fn fmt_ms(ms: u128) -> String {
    if ms < 1000 { format!("{ms} ms") } else { format!("{:.1} s", ms as f64 / 1000.0) }
}

/// Edge picture (Sobel) of a square around `c` in a grey photo, as a see-through overlay.
/// Returns the image and its position/size in photo pixels.
pub(super) fn edge_image(g: &Gray, c: P2, half: f64) -> (egui::ColorImage, usize, usize, usize, usize) {
    let x0 = (c.0 - half).floor().max(0.0) as usize;
    let y0 = (c.1 - half).floor().max(0.0) as usize;
    let x1 = ((c.0 + half).ceil() as usize).min(g.w.saturating_sub(1)).max(x0);
    let y1 = ((c.1 + half).ceil() as usize).min(g.h.saturating_sub(1)).max(y0);
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut mag = vec![0.0f32; w * h];
    let mut mx = 1e-6f32;
    for y in 0..h {
        for x in 0..w {
            let (gx_, gy_) = ((x0 + x) as isize, (y0 + y) as isize);
            let p = |dx: isize, dy: isize| g.at_clamped(gx_ + dx, gy_ + dy);
            let sx = (p(1, -1) + 2.0 * p(1, 0) + p(1, 1)) - (p(-1, -1) + 2.0 * p(-1, 0) + p(-1, 1));
            let sy = (p(-1, 1) + 2.0 * p(0, 1) + p(1, 1)) - (p(-1, -1) + 2.0 * p(0, -1) + p(1, -1));
            let m = (sx * sx + sy * sy).sqrt();
            mag[y * w + x] = m;
            mx = mx.max(m);
        }
    }
    let mut rgba = vec![0u8; w * h * 4];
    for (i, m) in mag.iter().enumerate() {
        let v = (m / mx).powf(0.7);
        let a = if v < 0.12 { 0.0 } else { v };
        rgba[i * 4] = 60;
        rgba[i * 4 + 1] = 255;
        rgba[i * 4 + 2] = 255;
        rgba[i * 4 + 3] = (a * 255.0) as u8;
    }
    (egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), x0, y0, w, h)
}

/// One-line summary of a fine-alignment run.
pub(super) fn fine_summary(st: &fine_align::FineStats) -> String {
    format!(
        "Fine alignment: {} of {} patches usable · {} control areas · {} points fine-tuned, {} not updated (low correlation) · {} round(s) · {}\nRemaining shift {:.2} → {:.2} px · overlap difference {:.1} → {:.1} · point error mean/median/95 % {:.2}/{:.2}/{:.2} → {:.2}/{:.2}/{:.2} px",
        st.patches_valid,
        st.patches_total,
        st.areas,
        st.points_refined,
        st.points_not_updated,
        st.rounds,
        fmt_ms(st.ms),
        st.shift_before,
        st.shift_after,
        st.diff_before,
        st.diff_after,
        st.err_before[0],
        st.err_before[1],
        st.err_before[2],
        st.err_after[0],
        st.err_after[1],
        st.err_after[2]
    ) + &fine_attention(st)
}

/// "12 points removed in 3 passes" (only real points; the control areas are rebuilt and not counted).
pub(super) fn removed_text(removed: usize, passes: usize) -> String {
    let passes = passes.max(1);
    format!("{removed} point{} removed in {passes} pass{}", if removed == 1 { "" } else { "s" }, if passes == 1 { "" } else { "es" })
}

/// What of a fine-alignment run needs the person's attention (empty when nothing does).
pub(super) fn fine_attention(st: &fine_align::FineStats) -> String {
    let mut s = String::new();
    if st.locked_far > 0 {
        s += &format!(
            " · {} protected point(s) are off by more than {:.0} px (up to {:.1} px) and were left as they are – check them in the list of all points (“only protected”)",
            st.locked_far,
            st.locked_warn_px,
            st.locked_far_max
        );
    }
    if st.locked_unmatched > 0 {
        s += &format!(" · {} protected point(s) could not be confirmed ({}) and were left as they are – that does not mean they are wrong", st.locked_unmatched, fine_align::reasons_text(&st.locked_unmatched_reasons));
    }
    if st.no_test_spots {
        s += " · fine alignment changed nothing: no control areas to judge it with (switch on “Add control areas”)";
    }
    s
}

pub(super) fn mean_luma(img: &RgbImage) -> f64 {
    let n = (img.width() * img.height()).max(1) as f64;
    img.pixels().map(|p| p[0] as f64 + p[1] as f64 + p[2] as f64).sum::<f64>() / n
}

/// The value that occurs most often; the smallest one when several occur equally often. The answer must not
/// depend on the order of a hash map: it is asked again in every frame, and texts built on it would flicker.
pub(super) fn most_common(v: &[usize]) -> usize {
    let mut counts = std::collections::BTreeMap::new();
    for x in v {
        *counts.entry(*x).or_insert(0usize) += 1;
    }
    counts.into_iter().max_by_key(|&(k, c)| (c, std::cmp::Reverse(k))).map_or(0, |(k, _)| k)
}

/// Text and colour under a photo in the list: `in_main` = belongs to the biggest group of joined photos.
/// A photo without any point is joined to nothing, also when no photo is joined and its "group" is the biggest.
pub(super) fn photo_status(enabled: bool, in_main: bool, points: usize) -> (String, Color32) {
    if !enabled {
        ("left out".to_string(), MUTED)
    } else if in_main && points > 0 {
        (format!("{points} points"), GOOD)
    } else {
        ("no overlap found".to_string(), BAD)
    }
}

pub(super) fn hue(i: usize) -> Color32 {
    let h = (i as f32 * 0.618_034).fract();
    let c = egui::ecolor::Hsva::new(h, 0.75, 1.0, 1.0);
    c.into()
}

pub(super) fn dashed_rect(p: &egui::Painter, r: Rect, col: Color32) {
    let dash = 10.0;
    let gap = 7.0;
    let seg = |a: Pos2, b: Pos2| {
        let len = a.distance(b);
        let dir = (b - a) / len;
        let mut t = 0.0;
        while t < len {
            let e = (t + dash).min(len);
            p.line_segment([a + dir * t, a + dir * e], Stroke::new(2.0, col));
            t += dash + gap;
        }
    };
    seg(r.left_top(), r.right_top());
    seg(r.right_top(), r.right_bottom());
    seg(r.right_bottom(), r.left_bottom());
    seg(r.left_bottom(), r.left_top());
}

#[cfg(test)]
mod tests {
    #[test]
    fn cover_uv_cuts_the_longer_side_only() {
        use super::Vec2;
        let r = super::cover_uv(Vec2::new(200.0, 100.0), Vec2::new(50.0, 50.0));
        assert!((r.width() - 0.5).abs() < 1e-6 && (r.height() - 1.0).abs() < 1e-6 && (r.left() - 0.25).abs() < 1e-6);
        let r = super::cover_uv(Vec2::new(100.0, 200.0), Vec2::new(50.0, 50.0));
        assert!((r.width() - 1.0).abs() < 1e-6 && (r.height() - 0.5).abs() < 1e-6);
    }

    /// Icons come from `icons.rs` (one colour); a coloured emoji written into a text fails here.
    #[test]
    fn no_emoji_in_the_ui() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files: Vec<_> = std::fs::read_dir(root.join("app")).unwrap().map(|e| e.unwrap().path()).collect();
        files.extend(["patch_window.rs", "patch_viz.rs", "sky_points.rs"].map(|f| root.join(f)));
        let mut bad = Vec::new();
        for f in files.iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
            for (n, line) in std::fs::read_to_string(f).unwrap().lines().enumerate() {
                // U+2715 stands for the cross that the patch pictures draw
                if line.chars().any(|c| matches!(u32::from(c), 0x1F000..=0x1FAFF | 0x2600..=0x2714 | 0x2716..=0x27BF)) {
                    bad.push(format!("{}:{}: {}", f.file_name().unwrap().to_string_lossy(), n + 1, line.trim()));
                }
            }
        }
        assert!(bad.is_empty(), "use a constant of icons.rs instead of:\n{}", bad.join("\n"));
    }

    #[test]
    fn most_common_is_the_same_every_time_when_groups_are_equally_big() {
        // a new hash map has a new order: the old version gave a different answer from frame to frame
        for _ in 0..200 {
            assert_eq!(super::most_common(&[0, 1, 2, 3]), 0);
            assert_eq!(super::most_common(&[2, 2, 1, 1, 0]), 1);
        }
        assert_eq!(super::most_common(&[0, 1, 1]), 1);
        assert_eq!(super::most_common(&[]), 0);
    }

    #[test]
    fn a_photo_without_points_is_never_shown_as_joined() {
        use super::super::consts::{BAD, GOOD, MUTED};
        assert_eq!(super::photo_status(true, true, 0), ("no overlap found".to_string(), BAD));
        assert_eq!(super::photo_status(true, false, 7), ("no overlap found".to_string(), BAD));
        assert_eq!(super::photo_status(true, true, 7), ("7 points".to_string(), GOOD));
        assert_eq!(super::photo_status(false, true, 7), ("left out".to_string(), MUTED));
    }

    use super::*;

    #[test]
    fn removed_message_counts_points_and_passes() {
        assert_eq!(removed_text(12, 3), "12 points removed in 3 passes");
        assert_eq!(removed_text(1, 1), "1 point removed in 1 pass");
    }

    #[test]
    fn style_uses_central_constants() {
        let ctx = egui::Context::default();
        setup_style(&ctx);
        let st = ctx.style_of(egui::Theme::Dark);
        let w = &st.visuals.widgets;
        let want = CornerRadius::same(RADIUS);
        for (name, r) in [
            ("noninteractive", w.noninteractive.corner_radius),
            ("inactive", w.inactive.corner_radius),
            ("hovered", w.hovered.corner_radius),
            ("active", w.active.corner_radius),
            ("open", w.open.corner_radius),
        ] {
            assert_eq!(r, want, "widget state {name}");
        }
        assert_eq!(st.visuals.window_corner_radius, CornerRadius::same(RADIUS_ISLAND));
        assert_eq!(st.visuals.menu_corner_radius, CornerRadius::same(RADIUS_ISLAND));
        assert_eq!(st.spacing.item_spacing, Vec2::new(GAP, GAP_Y));
        assert_eq!(st.spacing.interact_size.y, ROW_H);
        const { assert!(BIG_H > ROW_H) };
    }

    /// The arguments of the call that starts at `open` (the index just after its `(`), split at top-level commas.
    fn call_args(src: &str, open: usize) -> Vec<String> {
        let (mut depth, mut cur, mut out) = (0i32, String::new(), Vec::new());
        for ch in src[open..].chars() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth == 0 => break,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => {
                    out.push(std::mem::take(&mut cur).trim().to_string());
                    continue;
                }
                _ => {}
            }
            cur.push(ch);
        }
        out.push(cur.trim().to_string());
        out
    }

    /// Every corner radius in the UI code comes from the `RADIUS…` constants; a number written
    /// into a painter call (other than 0) is what made the corners uneven before.
    #[test]
    fn no_hand_written_corner_radius_in_the_ui() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files: Vec<_> = std::fs::read_dir(root.join("app")).unwrap().map(|e| e.unwrap().path()).collect();
        files.extend(["patch_window.rs", "patch_viz.rs"].map(|f| root.join(f)));
        // (call, index of the radius argument)
        let calls = [("rect_filled(", 1), ("rect_stroke(", 1), ("CornerRadius::same(", 0), (".corner_radius(", 0)];
        let mut bad = Vec::new();
        for f in files.iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
            let all = std::fs::read_to_string(f).unwrap();
            // test code draws nothing
            let src = all.split("#[cfg(test)]").next().unwrap_or_default();
            for (call, arg) in calls {
                for (at, _) in src.match_indices(call) {
                    let Some(a) = call_args(src, at + call.len()).into_iter().nth(arg) else { continue };
                    let num = a.trim_end_matches("f32").trim_end_matches("u8").trim_end_matches('_');
                    if num.parse::<f32>().is_ok_and(|v| v != 0.0) {
                        let line = src[..at].lines().count();
                        bad.push(format!("{}:{line}: {call}… {a}", f.file_name().unwrap().to_string_lossy()));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "use a RADIUS… constant of consts.rs instead of:
{}", bad.join("
"));
    }

    /// Colours come from the palette in `consts.rs`; a colour written as numbers anywhere else in the UI
    /// fails here. Colours computed from other colours or from picture data are allowed.
    #[test]
    fn no_hand_written_colours_in_the_ui() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files: Vec<_> = std::fs::read_dir(root.join("app")).unwrap().map(|e| e.unwrap().path()).collect();
        files.extend(["patch_window.rs", "patch_viz.rs"].map(|f| root.join(f)));
        files.retain(|f| f.extension().is_some_and(|e| e == "rs") && !f.ends_with("consts.rs"));
        let calls = ["Color32::from_rgb(", "Color32::from_gray(", "Color32::from_rgba_unmultiplied(", "Color32::from_rgba_premultiplied(", "Color32::from_rgba_unmultiplied_const("];
        let mut bad = Vec::new();
        for f in &files {
            let all = std::fs::read_to_string(f).unwrap();
            let src = all.split("#[cfg(test)]").next().unwrap_or_default();
            for call in calls {
                for (at, _) in src.match_indices(call) {
                    let args = call_args(src, at + call.len());
                    if colour_is_written(&args) {
                        let line = src[..at].lines().count();
                        bad.push(format!("{}:{line}: {call}{})", f.file_name().unwrap().to_string_lossy(), args.join(", ")));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "use a colour from consts.rs (or add one there) instead of:
{}", bad.join("
"));
    }

    /// A colour is "written" when its colour channels (not the alpha) are plain numbers.
    fn colour_is_written(args: &[String]) -> bool {
        let channels = if args.len() == 1 { args } else { &args[..args.len().min(3)] };
        !channels.is_empty() && channels.iter().all(|a| a.trim_end_matches("u8").trim().parse::<u32>().is_ok())
    }

    #[test]
    fn the_colour_check_tells_written_from_computed_colours() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(colour_is_written(&s(&["48", "52", "61"])));
        assert!(colour_is_written(&s(&["90"])));
        assert!(colour_is_written(&s(&["255", "80", "80", "160"])));
        assert!(!colour_is_written(&s(&["c.r()", "c.g()", "c.b()", "alpha"])));
        assert!(!colour_is_written(&s(&["MASK_RED.r()", "MASK_RED.g()", "MASK_RED.b()", "MASK_ALPHA"])));
        assert!(!colour_is_written(&s(&["(c[0] * 255.0) as u8", "(c[1] * 255.0) as u8", "(c[2] * 255.0) as u8"])));
    }

    #[test]
    fn tiles_wrap_into_rows_that_fit() {
        assert_eq!(tiles_per_row(1000.0, 216.0, 8.0), 4); // 4*216 + 3*8 = 888
        assert_eq!(tiles_per_row(888.0, 216.0, 8.0), 4);
        assert_eq!(tiles_per_row(887.0, 216.0, 8.0), 3);
        assert_eq!(tiles_per_row(100.0, 216.0, 8.0), 1, "a narrow window still shows one per row");
        assert_eq!(tiles_per_row(0.0, 216.0, 8.0), 1);
    }

    #[test]
    fn the_radius_check_finds_a_written_number() {
        let src = "p.rect_filled(Rect::from_min_max(a, b), 8.0, fill);";
        let at = src.find("rect_filled(").unwrap() + "rect_filled(".len();
        assert_eq!(call_args(src, at), ["Rect::from_min_max(a, b)", "8.0", "fill"]);
    }
}
