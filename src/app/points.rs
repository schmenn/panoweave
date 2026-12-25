use super::*;

impl PanoApp {
    /// Two different photos that exist (photos may have been removed). Needs at least two photos.
    pub(super) fn points_sync_pair(&mut self) {
        let n = self.photos.len();
        self.pe.a = self.pe.a.min(n - 1);
        self.pe.b = self.pe.b.min(n - 1);
        if self.pe.a == self.pe.b {
            self.pe.b = if self.pe.a + 1 < n { self.pe.a + 1 } else { 0 };
        }
    }

    pub(super) fn ui_points(&mut self, ui: &mut egui::Ui) {
        let n = self.photos.len();
        if n < 2 {
            ui.label("Add at least two photos first.");
            return;
        }
        self.points_sync_pair();
        if self.click.pair != (self.pe.a, self.pe.b) {
            // other photos on screen (switch, swap sides, photo removed): the clicks were made in the old ones
            self.click = ClickState { pair: (self.pe.a, self.pe.b), ..Default::default() };
        }
        self.area_sync_pair();
        let ctx = ui.ctx().clone();
        let (a, b) = (self.pe.a, self.pe.b);
        self.points_tools(ui);
        match self.pe.tool {
            PointTool::PatchClick => self.click_panel(ui),
            PointTool::Area => self.area_panel(ui),
            _ => {}
        }

        self.ensure_tex(&ctx, a);
        self.ensure_tex(&ctx, b);
        self.request_full(a);
        self.request_full(b);
        // drop big textures of photos that are no longer shown
        self.full_tex.retain(|k, _| *k == a || *k == b);


        let avail = ui.available_size();
        let pane_w = ((avail.x - GAP) / 2.0).max(60.0);
        let header_h = ROW_H + GAP_Y;
        // below the photos: the hint line
        let pane_h = (avail.y - header_h - GAP_Y - ROW_H).max(100.0);
        let mut events: Vec<PaneEvent> = Vec::new();
        let mut geo = [PaneGeo::default(); 2];
        let pair_idx: Vec<usize> = (0..self.cps.len()).filter(|&k| (self.cps[k].a == a && self.cps[k].b == b) || (self.cps[k].a == b && self.cps[k].b == a)).collect();
        // positions of the pair's points per pane (work px)
        let pts: Vec<(usize, P2, P2)> = pair_idx
            .iter()
            .map(|&k| {
                let c = &self.cps[k];
                let (pa, pb) = if c.a == a { (c.pa, c.pb) } else { (c.pb, c.pa) };
                (k, self.to_px(a, pa), self.to_px(b, pb))
            })
            .collect();
        self.sync_selection();
        self.sync_lasso();
        let frame = self.selection_frame();
        let mut new_a = a;
        let mut new_b = b;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for pane in [Pane::A, Pane::B] {
                let lay = PaneLayout { a, b, n, pane_w, pane_h, frame };
                ui.allocate_ui_with_layout(Vec2::new(pane_w, header_h + pane_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    self.draw_pane(ui, pane, &lay, &pts, &mut events, &mut geo, &mut new_a, &mut new_b);
                });
            }
        });
        self.points_hint(ui);
        if new_a != a || new_b != b {
            if new_a != a && new_a == b {
                new_b = a; // keep two different photos
            }
            self.pe.a = new_a;
            self.pe.b = new_b;
            self.pe.selected = None;
            self.pe.sel.clear();
            self.pe.pending = None;
            return;
        }
        self.handle_pane_events(events, &geo, &pts);
        if ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) {
            self.delete_selected();
        }
        if ui.input(|i| i.key_pressed(egui::Key::L) && !i.modifiers.any()) && !ui.ctx().egui_wants_keyboard_input() {
            self.toggle_lock_selected();
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !ui.ctx().egui_wants_keyboard_input() {
            self.lasso_enter(&pts);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Esc cancels a lasso or a half-placed point first, otherwise it leaves the tool
            self.pe.sel_drag = None;
            if self.area_escape() {
                // the area tool took the key (cancelled a drag or cleared the rectangles)
            } else if self.pe.lasso.busy() {
                self.pe.lasso.cancel();
            } else if self.pe.pending.take().is_none() {
                if self.pe.tool == PointTool::Add && self.pe.fresh.take().is_some() {
                    // the next click in the add tool starts a new point
                    self.pe.selected = None;
                    self.set_status("Point finished. The next click starts a new point.", MUTED);
                } else {
                    self.pe.tool = PointTool::Edit;
                }
            }
        }
    }

    /// The tools in one row. Names where there is room, otherwise only the icons (the name is in the tooltip); the
    /// row never wraps, so the photos keep their place.
    fn points_tools(&mut self, ui: &mut egui::Ui) {
        const TOOLS: [(PointTool, &str, &str, &str); 3] = [
            (PointTool::Edit, IC_SELECT, "Select", "Click a point to select it, drag it to move it, Delete removes it. Dragging empty space moves the photo, the wheel zooms."),
            (PointTool::Add, IC_ADD, "Add point", "Click a spot in one photo, then the same spot in the other. Points snap to the exact spot automatically. Press again when done."),
            (PointTool::PatchClick, IC_PATCH, "Patch click", "Click roughly the same spot left and right: the spot is refined by patch matching (also with different zoom) and more matching patches around it are proposed."),
        ];
        const SHAPES: [(PointTool, &str, &str, &str); 4] = [
            (PointTool::Edit, IC_CLICK, "Click", "Click a point to select it (Shift/Ctrl+click adds or takes it out), drag it to move it."),
            (PointTool::SelectRect, IC_RECT, "Rectangle", "Drag a rectangle on empty space to select the points inside. Shift adds to the selection, Ctrl takes points out. Points can still be dragged."),
            (PointTool::SelectLasso, IC_LASSO, "Lasso", select_shapes::LASSO_TIP),
            (PointTool::SelectBrush, IC_BRUSH, "Brush", "Click or paint over points to select them. Ctrl takes points out again."),
        ];
        let text = |icon: &str, name: &str, full: bool| if full { format!("{icon}  {name}") } else { icon.to_string() };
        let pad = 2.0 * ui.spacing().button_padding.x + GAP;
        let width = |t: String| ui.painter().layout_no_wrap(t, FontId::proportional(14.5), TEXT).size().x + pad;
        let tools = |full| TOOLS.iter().map(|t| width(text(t.1, t.2, full))).sum::<f32>() + width(text(IC_AREA, "Area", full));
        let shapes = |full| SHAPES.iter().map(|t| width(text(t.1, t.2, full))).sum::<f32>();
        // the line between the groups, undo, redo and the button of the right side
        let rest = 3.0 * GAP + 3.0 * width(IC_UNDO.to_string());
        let room = ui.available_width() - rest;
        // the shapes count even when another tool is on: the names must not come and go with the tool
        let (full_tools, full_shapes) = (tools(true) + shapes(false) <= room, tools(true) + shapes(true) <= room);
        ui.horizontal(|ui| {
            if !full_tools {
                // icons alone stand closer together, so they fit into the smallest window
                ui.spacing_mut().button_padding.x = 7.0;
                ui.spacing_mut().item_spacing.x = 4.0;
            }
            let selecting = self.pe.tool == PointTool::Edit || self.pe.tool.is_select();
            for (tool, icon, name, tip) in TOOLS {
                let on = if tool == PointTool::Edit { selecting } else { self.pe.tool == tool };
                if ui.add(egui::Button::selectable(on, text(icon, name, full_tools))).on_hover_text(format!("{name}: {tip}")).clicked() {
                    self.pe.tool = if tool == PointTool::Edit { tool } else { PointTool::toggle(self.pe.tool, tool) };
                    self.pe.pending = None;
                    self.pe.sel_drag = None;
                }
            }
            self.area_tool_button(ui, &text(IC_AREA, "Area", full_tools));
            // the selection shapes belong to Select: shown only while it is on
            if selecting {
                ui.separator();
                for (tool, icon, name, tip) in SHAPES {
                    if ui.add(egui::Button::selectable(self.pe.tool == tool, text(icon, name, full_shapes))).on_hover_text(format!("{name}: {tip}")).clicked() {
                        self.pe.tool = tool;
                        self.pe.pending = None;
                        self.pe.sel_drag = None;
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.points_side_button(ui);
                let icon = |t: &str| egui::Button::new(t).fill(Color32::TRANSPARENT);
                let tip = self.undo.redo_label().map_or("Redo".to_string(), |w| format!("Redo {w} (Ctrl+Y)"));
                if ui.add_enabled(self.undo.can_redo(), icon(IC_REDO)).on_hover_text(tip).clicked() {
                    self.redo_last();
                }
                let tip = self.undo.undo_label().map_or("Undo".to_string(), |w| format!("Undo {w} (Ctrl+Z)"));
                if ui.add_enabled(self.undo.can_undo(), icon(IC_UNDO)).on_hover_text(tip).clicked() {
                    self.undo_last();
                }
            });
        });
    }

    /// One line under the photos: the setting of the tool in use and what to do next. Always the same height.
    fn points_hint(&mut self, ui: &mut egui::Ui) {
        let (hint, next) = match self.pe.tool {
            PointTool::PatchClick => (self.click_hint(), true),
            PointTool::Area => (self.area_hint(), true),
            PointTool::SelectLasso => (select_shapes::LASSO_POINTS_HINT, false),
            t if t.is_select() => ("Drag in a photo to select points (the right mouse button still moves the photo) · Shift adds, Ctrl takes out · Delete removes the selection, protected points stay · Esc leaves the tool", false),
            PointTool::Add => {
                let t = match self.pe.pending {
                    Some((Pane::A, _)) => "Now click the same spot in the RIGHT photo – it snaps to the exact spot.",
                    Some((Pane::B, _)) => "Now click the same spot in the LEFT photo – it snaps to the exact spot.",
                    None if self.pe.fresh.is_some_and(|f| Some(f.0) == self.pe.selected) => "Wrong spot? Click again in the photo where the program searched (Alt: no snapping). A click in the photo you started in begins the next point.",
                    None => "Click a distinctive spot (a corner, a sharp detail) in either photo. Esc cancels. Alt+click: no snapping.",
                };
                (t, true)
            }
            _ => ("Click a point to select it · drag it to move it · scroll to zoom · double-click to fit · Delete removes it", false),
        };
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), ROW_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_height(ROW_H);
            if self.pe.tool == PointTool::Add {
                ui.checkbox(&mut self.auto_grow, "then find more").on_hover_text("After each point, more matching points around it are searched automatically.");
            }
            if self.pe.tool == PointTool::SelectBrush {
                if self.pe.brush_px < 1.0 {
                    self.pe.brush_px = select_shapes::BRUSH_PX_DEFAULT;
                }
                ui.add(egui::DragValue::new(&mut self.pe.brush_px).range(select_shapes::BRUSH_PX_RANGE).speed(0.5).prefix("Radius ").suffix(" px"));
            }
            ui.add(egui::Label::new(RichText::new(hint).small().color(if next { ACCENT } else { MUTED })).truncate()).on_hover_text(hint);
        });
    }
}
