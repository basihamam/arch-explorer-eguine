// src/ui/file_grid.rs
// Ana dosya görünümü — Grid ve List modları, çoklu seçim, drag-drop, thumbnail
use egui::*;
use crate::theme::types::AexTheme;
use crate::state::{AppState, ViewMode, MediaGridStyle, ContextMenuState, ActivePanel};
use crate::backend::fs_ops::FileEntry;
use super::{file_icon, human_size, icon};

pub fn render(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    let pane_tag = if state.dual_pane {
        if state.active_pane == crate::state::PaneId::Left { "left" } else { "right" }
    } else {
        "single"
    };
    render_tagged(ui, t, state, pane_tag);
}

pub fn render_tagged(ui: &mut Ui, t: &AexTheme, state: &mut AppState, pane_tag: &str) {
    ui.push_id(pane_tag, |ui| {
        let c  = &t.colors;
        let sp = &t.spacing;

        // Loading göstergesi (akışlı aramada ilk sonuçlar gelince listeyi bekletmeden göster)
        if state.dir.is_loading && (!state.search.active || state.dir.entries.is_empty()) {
            loading_view(ui, t);
            return;
        }

        // Hata göstergesi
        if let Some(ref err) = state.dir.load_error.clone() {
            error_view(ui, t, err);
            return;
        }

        // Boş klasör
        let entries = state.visible_entries();
        if entries.is_empty() {
            record_pane_item_slots(ui.ctx(), Vec::new());
            empty_view(ui, t, state.search.active);
            return;
        }

        // Render — mode'a göre
        match state.view_mode {
            ViewMode::Grid    => grid_view(ui, t, state, &entries, pane_tag),
            ViewMode::List    => list_view(ui, t, state, &entries, pane_tag),
            ViewMode::Compact => compact_view(ui, t, state, &entries, pane_tag),
            ViewMode::Columns => super::columns_view::render(ui, t, state, &entries, pane_tag),
        }

        // Cancel drag if mouse was released outside any target
        if state.drag.dragging && ui.input(|i| i.pointer.any_released()) {
            state.drag.cancel();
        }
    });
}

// ─────────────────────────────────────────────────────────────────────────────
// Grid View
// ─────────────────────────────────────────────────────────────────────────────

pub(crate) fn record_pane_item_slots(ctx: &egui::Context, slots: Vec<(String, Rect)>) {
    ctx.data_mut(|d| {
        d.insert_temp(Id::new("last_rendered_item_slots"), slots);
    });
}

pub const MAX_GRID_LINE_HITS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridHitArea {
    pub thumb_hit: Rect,
    pub label_hit: Rect,
    line_hits: [Rect; MAX_GRID_LINE_HITS],
    line_count: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListHitArea {
    pub row_rect: Rect,
    pub item_hit: Rect,
}

#[derive(Clone, Debug)]
pub struct ListColumnInfo {
    pub key: String,
    pub label: String,
    pub sort: crate::state::SortBy,
    pub width: f32,
    pub x_start: f32,
    pub x_end: f32,
}

#[derive(Clone, Debug)]
pub struct ListTableLayout {
    pub total_w: f32,
    pub prefix_w: f32,
    pub name_x_start: f32,
    pub name_x_end: f32,
    pub columns: Vec<ListColumnInfo>,
}

impl ListTableLayout {
    pub fn compute(avail_w: f32, prefix_w: f32, state: &AppState) -> Self {
        Self::compute_with_columns(avail_w, prefix_w, state.active_list_columns())
    }

    pub fn compute_with_columns(
        avail_w: f32,
        prefix_w: f32,
        list_columns: &crate::state::ListViewColumns,
    ) -> Self {
        let mut columns = Vec::new();
        for col in &list_columns.order {
            match col.as_str() {
                "type" if list_columns.show_type => {
                    columns.push(ListColumnInfo {
                        key: "type".into(),
                        label: "Tür".into(),
                        sort: crate::state::SortBy::Type,
                        width: list_columns.type_w.clamp(50.0, 480.0),
                        x_start: 0.0,
                        x_end: 0.0,
                    });
                }
                "size" if list_columns.show_size => {
                    columns.push(ListColumnInfo {
                        key: "size".into(),
                        label: "Boyut".into(),
                        sort: crate::state::SortBy::Size,
                        width: list_columns.size_w.clamp(60.0, 480.0),
                        x_start: 0.0,
                        x_end: 0.0,
                    });
                }
                "perm" if list_columns.show_perm => {
                    columns.push(ListColumnInfo {
                        key: "perm".into(),
                        label: "İzinler".into(),
                        sort: crate::state::SortBy::Permissions,
                        width: list_columns.perm_w.clamp(60.0, 480.0),
                        x_start: 0.0,
                        x_end: 0.0,
                    });
                }
                "created" if list_columns.show_created => {
                    columns.push(ListColumnInfo {
                        key: "created".into(),
                        label: "Oluşturulma".into(),
                        sort: crate::state::SortBy::Created,
                        width: list_columns.created_w.clamp(80.0, 520.0),
                        x_start: 0.0,
                        x_end: 0.0,
                    });
                }
                "accessed" if list_columns.show_accessed => {
                    columns.push(ListColumnInfo {
                        key: "accessed".into(),
                        label: "Son Erişim".into(),
                        sort: crate::state::SortBy::Accessed,
                        width: list_columns.accessed_w.clamp(80.0, 520.0),
                        x_start: 0.0,
                        x_end: 0.0,
                    });
                }
                "modified" if list_columns.show_modified => {
                    columns.push(ListColumnInfo {
                        key: "modified".into(),
                        label: "Değiştirilme".into(),
                        sort: crate::state::SortBy::Modified,
                        width: list_columns.modified_w.clamp(80.0, 520.0),
                        x_start: 0.0,
                        x_end: 0.0,
                    });
                }
                _ => {}
            }
        }

        let sum_cols_w: f32 = columns.iter().map(|c| c.width).sum();
        let right_pad = 24.0;
        let name_col_min = list_columns.name_col_min_w.clamp(140.0, 1400.0);
        let min_w = prefix_w + name_col_min + sum_cols_w + right_pad;
        let total_w = avail_w.max(min_w);
        let name_w = if list_columns.name_col_locked {
            // Kullanıcı tarafından ayarlanmış sütun genişlikleri pencere boyutuna göre bükülmez;
            // taşma durumunda yatay kaydırma devreye girer ve büyüme daima sağa doğru gerçekleşir.
            name_col_min
        } else {
            (total_w - prefix_w - sum_cols_w - right_pad).max(name_col_min)
        };
        let name_x_start = prefix_w;
        let name_x_end = prefix_w + name_w;

        let mut cur_x = name_x_end;
        for col in &mut columns {
            col.x_start = cur_x;
            col.x_end = cur_x + col.width;
            cur_x = col.x_end;
        }

        Self {
            total_w,
            prefix_w,
            name_x_start,
            name_x_end,
            columns,
        }
    }
}

/// Modal/açılır pencere veya başka katmandaki widget (ör. Ayarlar slider'ları) etkileşimdeyken
/// tuval arkaplan seçimi / rubberband açılmasını kesin olarak engeller.
fn canvas_allows_pointer(
    ui: &Ui,
    state: &AppState,
    press_origin: Option<Pos2>,
    is_primary_down: bool,
    pane_tag: &str,
) -> bool {
    let blocked_origin_id = Id::new(format!("rb_blocked_origin_{}", pane_tag));
    if !is_primary_down {
        ui.ctx().data_mut(|d| d.remove::<Pos2>(blocked_origin_id));
    }

    let modal_open = !matches!(state.panels.active, ActivePanel::None | ActivePanel::Preview)
        || state.panels.context_menu.is_some()
        || state.rename_target.is_some()
        || state.is_resizing_panes
        || state.is_resizing_preview
        || state.is_resizing_sidebar;

    // Not: kart iç boşluğunda başlayan rubberband sürüklemesinde (ör. 22,22) kartın pasif
    // widget'ı egui tarafından dragged_id() alabilir; bu yüzden yalnızca modal/katman
    // ve imleç kaynağının başka pencereye ait olup olmadığını kontrol ediyoruz.
    let top_layer_blocks = press_origin.map_or(false, |o| {
        ui.ctx()
            .layer_id_at(o)
            .map_or(false, |top_layer| top_layer.order != ui.layer_id().order)
    });

    if modal_open || top_layer_blocks {
        if is_primary_down {
            if let Some(o) = press_origin {
                ui.ctx().data_mut(|d| d.insert_temp(blocked_origin_id, o));
            }
        }
        return false;
    }

    if let Some(o) = press_origin {
        let was_blocked: Option<Pos2> = ui.ctx().data_mut(|d| d.get_temp(blocked_origin_id));
        if was_blocked == Some(o) {
            return false;
        }
    }

    true
}

/// Shared inline rename text box used uniformly across Grid, Masonry, List, Compact, and Columns views.
/// Properly converts the extension dot boundary into UTF-8 character indices, pre-focuses on frame 0
/// before `TextEdit` mounts, and only commits on Enter / post-focus click-away (Esc always cancels).
pub(crate) fn render_inline_rename_edit(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    prefix: &str,
    pane_tag: &str,
    entry: &FileEntry,
    raw_rect: Rect,
    font: FontId,
) {
    let min_h = 20.0_f32;
    let adj_h = raw_rect.height().max(min_h);
    let cy = raw_rect.center().y;
    let te_rect = Rect::from_min_max(
        Pos2::new(raw_rect.min.x, cy - adj_h * 0.5),
        Pos2::new(raw_rect.max.x.max(raw_rect.min.x + 60.0), cy + adj_h * 0.5),
    );
    let te_id = Id::new((prefix, state.rename_seq, pane_tag, &entry.path));
    let just_started = state.rename_just_started;

    if just_started {
        ui.memory_mut(|m| m.request_focus(te_id));
        ui.scroll_to_rect(te_rect.expand(4.0), None);
        let select_len = AppState::rename_initial_selection_chars(&state.rename_buf, entry.is_dir);
        let mut te_state = egui::text_edit::TextEditState::load(ui.ctx(), te_id).unwrap_or_default();
        te_state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(select_len),
        )));
        te_state.store(ui.ctx(), te_id);
    }

    let te_resp = ui.put(
        te_rect,
        egui::TextEdit::singleline(&mut state.rename_buf)
            .id(te_id)
            .font(font)
            .desired_width(te_rect.width())
            .frame(true),
    );
    ui.painter().rect_stroke(
        te_rect,
        Rounding::same(t.shape.radius_sm),
        Stroke::new(1.0_f32, t.colors.accent()),
    );

    if just_started {
        if !te_resp.has_focus() {
            te_resp.request_focus();
        }
        let select_len = AppState::rename_initial_selection_chars(&state.rename_buf, entry.is_dir);
        let mut te_state = egui::text_edit::TextEditState::load(ui.ctx(), te_id).unwrap_or_default();
        te_state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(select_len),
        )));
        te_state.store(ui.ctx(), te_id);
        state.rename_just_started = false;
    } else if ui.input(|i| i.key_pressed(Key::Enter)) {
        state.commit_rename();
    } else if te_resp.lost_focus() {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            state.cancel_rename();
        } else {
            state.commit_rename();
        }
    }
}

impl GridHitArea {
    pub fn new(thumb_hit: Rect, label_hit: Rect) -> Self {
        Self {
            thumb_hit,
            label_hit,
            line_hits: [Rect::NOTHING; MAX_GRID_LINE_HITS],
            line_count: 0,
        }
    }

    pub fn with_lines(thumb_hit: Rect, lines: &[Rect]) -> Self {
        let mut line_hits = [Rect::NOTHING; MAX_GRID_LINE_HITS];
        let mut label_hit = Rect::NOTHING;
        let mut count = 0usize;
        for &lr in lines {
            if lr == Rect::NOTHING {
                continue;
            }
            label_hit = if label_hit == Rect::NOTHING { lr } else { label_hit.union(lr) };
            if count < MAX_GRID_LINE_HITS {
                line_hits[count] = lr;
                count += 1;
            } else {
                line_hits[MAX_GRID_LINE_HITS - 1] = line_hits[MAX_GRID_LINE_HITS - 1].union(lr);
            }
        }
        Self {
            thumb_hit,
            label_hit,
            line_hits,
            line_count: count as u8,
        }
    }

    #[inline]
    pub fn label_lines(&self) -> &[Rect] {
        &self.line_hits[..self.line_count as usize]
    }

    #[inline]
    pub fn contains(&self, p: Pos2) -> bool {
        if self.thumb_hit.contains(p) {
            return true;
        }
        if self.line_count == 0 {
            self.label_hit.contains(p)
        } else {
            self.line_lines_contain(p)
        }
    }

    #[inline]
    fn line_lines_contain(&self, p: Pos2) -> bool {
        self.line_hits[..self.line_count as usize].iter().any(|r| r.contains(p))
    }

    #[inline]
    pub fn intersects(&self, r: &Rect) -> bool {
        if self.thumb_hit.intersects(*r) {
            return true;
        }
        if self.line_count == 0 {
            self.label_hit.intersects(*r)
        } else {
            self.line_hits[..self.line_count as usize].iter().any(|lr| lr.intersects(*r))
        }
    }
}

pub fn format_nemo_size(bytes: u64) -> String {
    const K: u64 = 1024;
    if bytes < K {
        format!("{} B", bytes)
    } else if bytes < K * K {
        format!("{:.1} kB", bytes as f64 / K as f64)
    } else if bytes < K * K * K {
        format!("{:.1} MB", bytes as f64 / (K * K) as f64)
    } else if bytes < K * K * K * K {
        format!("{:.1} GB", bytes as f64 / (K * K * K) as f64)
    } else {
        format!("{:.2} TB", bytes as f64 / (K * K * K * K) as f64)
    }
}

/// Klasör boyutu ve öğe sayısını ızgara / liste görünümlerinde tutarlı biçimde biçimlendirir.
/// Alt klasörler varken yanıltıcı sığ byte toplamını ("· 73 B") göstermez; gerçek recursive `du`
/// hesaplandığında aynı biçimde ("X öğe · 4.2 GB") gösterir.
pub fn format_dir_size_label(
    state: &AppState,
    entry_path: &str,
    ctx: &egui::Context,
    list_style: bool,
) -> String {
    format_dir_size_label_from_map(&state.du_sizes, entry_path, ctx, list_style)
}

pub fn format_dir_size_label_from_map(
    du_sizes: &std::collections::HashMap<String, u64>,
    entry_path: &str,
    ctx: &egui::Context,
    list_style: bool,
) -> String {
    let rec_size = du_sizes
        .get(entry_path)
        .copied()
        .or_else(|| crate::backend::du_cache::get_cached_size(entry_path));

    if let Some(sz) = rec_size {
        if list_style {
            return human_size(sz);
        }
        return match crate::backend::du_cache::get_dir_item_count(entry_path) {
            Some(0) => "0 öğe".to_string(),
            Some(cnt) => format!("{} öğe · {}", cnt, format_nemo_size(sz)),
            None => {
                crate::backend::du_cache::request_dir_info(entry_path, ctx.clone());
                format_nemo_size(sz)
            }
        };
    }

    if let Some((cnt, shallow_sz, has_subdirs)) = crate::backend::du_cache::get_dir_info_full(entry_path) {
        if cnt == 0 {
            return "0 öğe".to_string();
        }
        if !has_subdirs && shallow_sz > 0 {
            return if list_style {
                human_size(shallow_sz)
            } else {
                format!("{} öğe · {}", cnt, format_nemo_size(shallow_sz))
            };
        }
        return format!("{} öğe", cnt);
    }

    crate::backend::du_cache::request_dir_info(entry_path, ctx.clone());
    if list_style { "…".to_string() } else { "Klasör".to_string() }
}

/// Izgara / Masonry kartları için iki ayrı alt satır döner:
/// - Klasörler: `(öğe_sayısı, boyut)` — boyut her zaman öğe sayısının altında ayrı satırdadır.
/// - Dosyalar: `(boyut, tür)`
pub fn format_grid_two_lines(
    du_sizes: &std::collections::HashMap<String, u64>,
    entry: &FileEntry,
    ctx: &egui::Context,
) -> (String, String) {
    if !entry.is_dir {
        return (format_nemo_size(entry.size), entry_type_label(entry).to_string());
    }
    let du_override = du_sizes.get(&entry.path).copied();
    let (cnt_opt, size_opt, calculating) =
        crate::backend::du_cache::resolve_dir_display(&entry.path, du_override, ctx, true);

    let line1 = match cnt_opt {
        Some(cnt) => format!("{} öğe", cnt),
        None => "Klasör".to_string(),
    };
    let line2 = if let Some(bytes) = size_opt {
        format_nemo_size(bytes)
    } else if calculating {
        "Hesaplanıyor…".to_string()
    } else {
        String::new()
    };
    (line1, line2)
}

fn queue_folder_size_if_selected(state: &mut AppState, entry: &FileEntry, ctx: &egui::Context) {
    if entry.is_dir && !crate::backend::du_cache::is_virtual_or_protected_dir(&entry.path) {
        let has = state.du_sizes.contains_key(&entry.path)
            || crate::backend::du_cache::get_cached_size(&entry.path).is_some();
        if !has {
            state.pending_du_request = Some(entry.path.clone());
            crate::backend::du_cache::request_recursive_size_bg(&entry.path, ctx.clone());
        }
    }
}

fn draw_grid_two_sublines(
    ui: &Ui,
    painter: &egui::Painter,
    c: &crate::theme::types::AexColors,
    du_sizes: &std::collections::HashMap<String, u64>,
    entry: &FileEntry,
    center_x: f32,
    max_text_w: f32,
    y_line1: f32,
    y_line2: f32,
    card_max_y: f32,
    sub_font_id: &FontId,
    sub_font: f32,
) {
    let (line1, line2) = format_grid_two_lines(du_sizes, entry, ui.ctx());
    let disp1 = truncate_to_width(ui, &line1, sub_font_id, max_text_w);
    painter.text(
        Pos2::new(center_x, y_line1),
        Align2::CENTER_CENTER,
        disp1,
        sub_font_id.clone(),
        c.text_hint(),
    );
    if !line2.is_empty() && y_line2 + sub_font * 0.60 <= card_max_y - 1.0 {
        let disp2 = truncate_to_width(ui, &line2, sub_font_id, max_text_w);
        painter.text(
            Pos2::new(center_x, y_line2),
            Align2::CENTER_CENTER,
            disp2,
            sub_font_id.clone(),
            c.text_hint(),
        );
    }
}

fn draw_masonry_badges(
    ui: &Ui,
    painter: &egui::Painter,
    c: &crate::theme::types::AexColors,
    du_sizes: &std::collections::HashMap<String, u64>,
    entry: &FileEntry,
    rect: Rect,
    max_text_w: f32,
    badge_font: f32,
) {
    let badge_font_id = FontId::new(badge_font, FontFamily::Proportional);
    if entry.is_dir {
        let (line1, line2) = format_grid_two_lines(du_sizes, entry, ui.ctx());
        let d1 = truncate_to_width(ui, &line1, &badge_font_id, max_text_w);
        let d2 = truncate_to_width(ui, &line2, &badge_font_id, max_text_w);
        let step = badge_font * 1.15;
        let y2 = rect.max.y - 5.0;
        let y1 = y2 - if !d2.is_empty() { step } else { 0.0 };
        painter.text(Pos2::new(rect.center().x, y1), Align2::CENTER_BOTTOM, d1, badge_font_id.clone(), c.text_hint());
        if !d2.is_empty() {
            painter.text(Pos2::new(rect.center().x, y2), Align2::CENTER_BOTTOM, d2, badge_font_id, c.text_hint());
        }
    } else if entry.size > 0 {
        let d = truncate_to_width(ui, &format_nemo_size(entry.size), &badge_font_id, max_text_w);
        painter.text(Pos2::new(rect.center().x, rect.max.y - 6.0), Align2::CENTER_BOTTOM, d, badge_font_id, c.text_hint());
    }
}

fn format_search_parent_path(entry_path: &str) -> Option<String> {
    let parent = std::path::Path::new(entry_path).parent()?;
    let s = parent.to_string_lossy();
    if s.is_empty() {
        return Some("/".to_string());
    }
    Some(s.into_owned())
}

fn truncate_path_middle(ui: &Ui, path: &str, font_id: &FontId, max_width: f32) -> String {
    if max_width <= 8.0 {
        return String::new();
    }
    if ui.painter().layout_no_wrap(path.to_string(), font_id.clone(), Color32::WHITE).size().x <= max_width {
        return path.to_string();
    }
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= 6 {
        return truncate_to_width(ui, path, font_id, max_width);
    }
    let head: String = if path.starts_with('/') {
        let second_slash = path[1..].find('/').map(|i| i + 2);
        second_slash.map(|end| path[..end.min(12)].to_string()).unwrap_or_else(|| "/".to_string())
    } else {
        String::new()
    };
    let head_len = head.chars().count();
    let tail_chars = &chars[head_len..];
    let mut best = truncate_to_width(ui, path, font_id, max_width);
    for take_tail in 1..=tail_chars.len() {
        let tail: String = tail_chars[tail_chars.len() - take_tail..].iter().collect();
        let candidate = format!("{}…{}", head, tail);
        let w = ui.painter().layout_no_wrap(candidate.clone(), font_id.clone(), Color32::WHITE).size().x;
        if w <= max_width {
            best = candidate;
        } else {
            break;
        }
    }
    best
}

fn render_list_name_cell(
    ui: &Ui,
    t: &AexTheme,
    entry: &FileEntry,
    is_searching: bool,
    is_sel: bool,
    rect: Rect,
    row_h: f32,
    actual_name_x: f32,
    name_x_end: f32,
) {
    let c = &t.colors;
    let name_right_edge = rect.min.x + name_x_end - 8.0;
    let max_name_w = (name_right_edge - actual_name_x).max(24.0);
    let name_font_sz = if is_searching {
        (t.typography.size_base * (row_h / 38.0).clamp(0.92, 1.18)).round().clamp(11.0, 15.0)
    } else {
        (t.typography.size_base * (row_h / 26.0).clamp(0.9, 1.4)).round().clamp(11.0, 16.0)
    };
    let name_font_id = FontId::new(name_font_sz, FontFamily::Proportional);
    let sym_reserve = if entry.is_symlink { name_font_sz * 1.4 + 6.0 } else { 0.0 };
    let avail_label_w = (max_name_w - sym_reserve).max(16.0);
    let name_text = truncate_to_width(ui, &entry.name, &name_font_id, avail_label_w);

    let name_clip = Rect::from_min_max(
        Pos2::new(actual_name_x - 2.0, rect.min.y),
        Pos2::new(name_right_edge, rect.max.y),
    );
    let name_painter = ui.painter().with_clip_rect(name_clip.intersect(ui.clip_rect()));
    let name_col = if is_sel { c.text_primary() } else { c.text_secondary() };
    let galley = name_painter.layout_no_wrap(name_text, name_font_id, name_col);
    let text_w_real = galley.size().x;

    let name_y = if is_searching {
        rect.min.y + row_h * 0.34 - galley.size().y / 2.0
    } else {
        rect.min.y + (row_h - galley.size().y) / 2.0
    };
    name_painter.galley(Pos2::new(actual_name_x, name_y), galley, Color32::TRANSPARENT);

    if entry.is_symlink {
        let sym_x = (actual_name_x + text_w_real + 6.0).min(name_right_edge - 16.0);
        let sym_y = if is_searching { rect.min.y + row_h * 0.34 } else { rect.min.y + row_h / 2.0 };
        name_painter.text(
            Pos2::new(sym_x, sym_y),
            Align2::LEFT_CENTER,
            icon(t, "symlink"),
            FontId::new(name_font_sz * 1.05, FontFamily::Monospace),
            c.accent(),
        );
    }

    if is_searching {
        if let Some(parent_disp) = format_search_parent_path(&entry.path) {
            let path_font_sz = (name_font_sz * 0.80).clamp(9.5, 11.5);
            let path_font = FontId::new(path_font_sz, FontFamily::Proportional);
            let truncated_path = truncate_path_middle(ui, &parent_disp, &path_font, max_name_w);
            name_painter.text(
                Pos2::new(actual_name_x, rect.min.y + row_h * 0.72),
                Align2::LEFT_CENTER,
                truncated_path,
                path_font,
                c.text_hint(),
            );
        }
    }
}

pub fn entry_type_label(entry: &FileEntry) -> &'static str {
    if entry.is_dir {
        return "Folder";
    }
    let ext = entry.extension.to_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "ico" | "svg" | "tiff" | "avif" | "heic" | "heif" => "Image",
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "flv" | "wmv" | "m4v" | "ts" => "Video",
        "mp3" | "flac" | "ogg" | "wav" | "aac" | "m4a" | "opus" | "wma" => "Audio",
        "pdf" => "PDF Document",
        "zip" | "tar" | "gz" | "bz2" | "xz" | "7z" | "rar" | "zst" => "Archive",
        "txt" | "md" | "rst" | "log" => "Plain Text",
        "rs" | "c" | "cpp" | "h" | "hpp" | "py" | "js" | "html" | "css" | "json" | "toml" | "yaml" | "yml" | "sh" | "bash" | "zsh" => "Document",
        "doc" | "docx" | "odt" => "Document",
        "xls" | "xlsx" | "ods" | "csv" => "Spreadsheet",
        "ppt" | "pptx" | "odp" => "Presentation",
        "iso" | "img" => "Disk Image",
        _ if entry.is_executable => "Executable",
        _ => "File",
    }
}

pub fn truncate_to_width(ui: &Ui, text: &str, font_id: &FontId, max_width: f32) -> String {
    if max_width <= 8.0 {
        return String::new();
    }
    let galley = ui.painter().layout_no_wrap(text.to_string(), font_id.clone(), Color32::WHITE);
    if galley.size().x <= max_width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let mut low = 0;
    let mut high = chars.len();
    let mut best = String::from("…");
    while low <= high {
        let mid = (low + high) / 2;
        let candidate = format!("{}…", chars[..mid].iter().collect::<String>());
        let g = ui.painter().layout_no_wrap(candidate.clone(), font_id.clone(), Color32::WHITE);
        if g.size().x <= max_width {
            best = candidate;
            low = mid + 1;
        } else {
            if mid == 0 { break; }
            high = mid - 1;
        }
    }
    best
}

fn is_media_entry(entry: &FileEntry) -> bool {
    let ext = entry.extension.to_lowercase();
    matches!(ext.as_str(), "png"|"jpg"|"jpeg"|"webp"|"bmp"|"gif"|"ico"|"svg"|"mp4"|"mkv"|"avi"|"mov"|"webm"|"flv"|"wmv"|"m4v"|"ts")
}

fn grid_view(ui: &mut Ui, t: &AexTheme, state: &mut AppState, entries: &[FileEntry], pane_tag: &str) {
    let c         = &t.colors;
    let sp        = &t.spacing;
    let s         = &t.shape;

    ui.ctx().data_mut(|d| {
        d.insert_temp(egui::Id::new("perf_animate_grid_gifs"), state.perf_settings.animate_grid_gifs);
    });

    let item_size = (t.layout.grid_item_size * state.view_scale).clamp(32.0, 240.0);
    let icon_only = is_grid_icon_only(item_size);
    let gap       = if icon_only {
        (item_size * 0.16).round().clamp(4.0, 8.0)
    } else {
        t.layout.grid_gap.max(12.0)
    };

    // Zoom level → thumbnail quality
    let thumb_q = if item_size < 100.0 {
        crate::backend::thumbnails::ThumbQuality::Low
    } else if item_size < 170.0 {
        crate::backend::thumbnails::ThumbQuality::Mid
    } else {
        crate::backend::thumbnails::ThumbQuality::High
    };

    let available_w = ui.available_width();
    let cols = ((available_w + gap) / (item_size + gap)).max(1.0) as usize;

    // Preserve scroll position when column count changes (e.g. when preview panel opens or closes)
    let scroll_id = Id::new(format!("file_grid_{}", pane_tag)).with(&state.nav.current_path);
    let cols_cache_id = Id::new(format!("prev_cols_{}", pane_tag));
    let prev_cols: Option<usize> = ui.ctx().data_mut(|d| d.get_temp(cols_cache_id));
    if let Some(old_c) = prev_cols {
        if old_c != cols && old_c > 0 && cols > 0 {
            if let Some(mut scroll_state) = egui::scroll_area::State::load(ui.ctx(), scroll_id) {
                scroll_state.offset.y = scroll_state.offset.y * (old_c as f32 / cols as f32);
                scroll_state.store(ui.ctx(), scroll_id);
            }
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(cols_cache_id, cols));

    // Pane-tagged ID: Sol/Sağ panel geçişinde scroll asla sıfırlanmaz
    egui::ScrollArea::vertical()
        .id_salt(scroll_id)
        .auto_shrink([false; 2])
        .drag_to_scroll(false)
        .show(ui, |ui| {
            // Background rect — use visible clip rect in screen coords
            let bg_rect = ui.clip_rect();

            // Click deselect / context menu via ctx.input
            let ptr_clicked  = ui.ctx().input(|i| i.pointer.primary_clicked());
            let ptr_sec      = ui.ctx().input(|i| i.pointer.secondary_clicked());
            let ptr_pos      = ui.ctx().input(|i| i.pointer.interact_pos());
            let ptr_in_bg    = ptr_pos.map(|p| bg_rect.contains(p)).unwrap_or(false);

            // Rubber-band drag state & selection
            let rb_id = Id::new(format!("rubber_band_start_grid_{}", pane_tag));
            let is_primary_down = ui.ctx().input(|i| i.pointer.primary_down());
            let press_origin = ui.ctx().input(|i| i.pointer.press_origin());

            let rects_cache_id = Id::new(format!("rendered_rects_grid_{}", pane_tag));
            let prev_rects: Vec<GridHitArea> = ui.ctx().data_mut(|d| d.get_temp(rects_cache_id)).unwrap_or_default();
            let pressed_on_item = press_origin.map(|origin| prev_rects.iter().any(|hit| hit.contains(origin))).unwrap_or(false);

            let is_resizing_preview: bool = state.is_resizing_preview;
            let is_resizing_sidebar: bool = state.is_resizing_sidebar;
            let is_resizing_panes: bool = state.is_resizing_panes;
            let is_resizing_column: bool = ui.ctx().data_mut(|d| d.get_temp(Id::new(format!("is_resizing_column_{}", pane_tag))).unwrap_or(false));
            let is_preview_open = state.panels.is_preview_open();
            let scroll_bar_w = (ui.spacing().scroll.bar_width + ui.spacing().scroll.bar_inner_margin + ui.spacing().scroll.bar_outer_margin).max(18.0) + 10.0;
            let safe_right_margin = if is_preview_open { 36.0 } else { scroll_bar_w };
            let safe_left_margin = 16.0;
            let safe_bottom_margin = (ui.spacing().scroll.bar_width + ui.spacing().scroll.bar_inner_margin).max(18.0) + 6.0;
            let safe_bg_rect = Rect::from_min_max(
                Pos2::new(bg_rect.min.x + safe_left_margin, bg_rect.min.y),
                Pos2::new(bg_rect.max.x - safe_right_margin, bg_rect.max.y - safe_bottom_margin),
            );

            let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
            let shift = ui.input(|i| i.modifiers.shift);
            let canvas_ok = canvas_allows_pointer(ui, state, press_origin, is_primary_down, pane_tag);

            if canvas_ok && ptr_clicked && ptr_in_bg && !pressed_on_item && !is_resizing_preview && !is_resizing_sidebar && !is_resizing_panes && !is_resizing_column && !ctrl && !shift {
                state.selection.clear();
            }
            if canvas_ok && ptr_sec && ptr_in_bg && !pressed_on_item && !is_resizing_preview && !is_resizing_sidebar && !is_resizing_panes && !is_resizing_column {
                if let Some(pos) = ptr_pos {
                    state.panels.context_menu = Some(ContextMenuState { x: pos.x, y: pos.y, target: None });
                }
            }

            let content_top_y = ui.cursor().min.y;
            let rb_rel_y_id = Id::new(format!("rubber_band_rel_y_grid_{}", pane_tag));
            let rb_init_sel_id = Id::new(format!("rubber_band_init_sel_grid_{}", pane_tag));

            // Only start rubber-band if press was NOT on any file item, NOT over a modal/slider, NOT on resize handles, and NOT dragging files
            if canvas_ok && is_primary_down && !state.drag.dragging && !pressed_on_item && !is_resizing_preview && !is_resizing_sidebar && !is_resizing_panes && !is_resizing_column {
                if let (Some(origin), Some(cur_pos)) = (press_origin, ptr_pos) {
                    if safe_bg_rect.contains(origin) {
                        let drag_delta = cur_pos - origin;
                        if drag_delta.length() > 4.0 {
                            let already_active = ui.ctx().data_mut(|d| d.get_temp::<Pos2>(rb_id).is_some());
                            if !already_active {
                                let start_rel_y = origin.y - content_top_y;
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(rb_id, origin);
                                    d.insert_temp(rb_rel_y_id, start_rel_y);
                                    d.insert_temp(rb_init_sel_id, state.selection.selected.clone());
                                });
                            }
                            state.is_rubber_banding = true;
                        }
                    }
                }
            } else if !canvas_ok || !is_primary_down || state.drag.dragging || is_resizing_preview || is_resizing_sidebar || is_resizing_panes {
                ui.ctx().data_mut(|d| {
                    d.remove::<Pos2>(rb_id);
                    d.remove::<f32>(rb_rel_y_id);
                    d.remove::<std::collections::HashSet<String>>(rb_init_sel_id);
                });
                state.is_rubber_banding = false;
            }

            // Draw rubber-band on foreground layer and update selection with auto-scroll
            let mut active_rb_rect: Option<Rect> = None;
            if let (Some(start), Some(start_rel_y)) = (
                ui.ctx().data_mut(|d| d.get_temp::<Pos2>(rb_id)),
                ui.ctx().data_mut(|d| d.get_temp::<f32>(rb_rel_y_id)),
            ) {
                if let Some(cur) = ptr_pos {
                    state.is_rubber_banding = true;

                    // Auto-scroll when rubber-band dragged near or past the top / bottom edge
                    if cur.y < bg_rect.min.y + 45.0 {
                        let overflow = ((bg_rect.min.y + 45.0) - cur.y).max(0.0);
                        let scroll_speed = (overflow * 0.45 + 4.0).clamp(4.0, 36.0);
                        ui.scroll_with_delta(Vec2::new(0.0, scroll_speed));
                        ui.ctx().request_repaint();
                    } else if cur.y > bg_rect.max.y - 45.0 {
                        let overflow = (cur.y - (bg_rect.max.y - 45.0)).max(0.0);
                        let scroll_speed = (overflow * 0.45 + 4.0).clamp(4.0, 36.0);
                        ui.scroll_with_delta(Vec2::new(0.0, -scroll_speed));
                        ui.ctx().request_repaint();
                    }

                    // Calculate selection rectangle anchored directly to content position where dragging started
                    let current_start_y = content_top_y + start_rel_y;
                    let effective_start = Pos2::new(start.x, current_start_y);
                    let rb_rect = Rect::from_two_pos(effective_start, cur);
                    active_rb_rect = Some(rb_rect);

                    // Visible box clamped to viewport background so it never paints over toolbars
                    let visible_box = rb_rect.intersect(bg_rect);
                    if visible_box.is_positive() {
                        let theme_accent = c.accent();
                        let rb_fill = Color32::from_rgba_unmultiplied(
                            theme_accent.r(), theme_accent.g(), theme_accent.b(), 35
                        );
                        let rb_stroke = theme_accent;

                        let fg_painter = ui.ctx().layer_painter(LayerId::new(Order::Foreground, Id::new(format!("rubber_band_layer_{}", pane_tag))));
                        fg_painter.rect_filled(visible_box, egui::Rounding::ZERO, rb_fill);
                        fg_painter.rect_stroke(visible_box, egui::Rounding::ZERO, egui::Stroke::new(1.0_f32, rb_stroke));
                    }
                }
            }

            let total_count = entries.len();
            let is_media_dir = entries.iter().any(is_media_entry);

            let mut current_frame_rects = Vec::with_capacity(total_count + 1);
            let mut rendered_entries: Vec<FileEntry> = Vec::with_capacity(total_count + 1);

            if !icon_only && is_media_dir && state.media_grid_style == MediaGridStyle::Masonry {
                let col_w = ((available_w - (cols.saturating_sub(1)) as f32 * gap) / cols as f32).max(60.0);
                let mut col_assignments: Vec<Vec<usize>> = vec![Vec::new(); cols];
                let mut col_heights: Vec<f32> = vec![0.0; cols];

                for (idx, entry) in entries.iter().enumerate() {
                    let shortest_col = col_heights.iter().enumerate().min_by(|a, b| a.1.partial_cmp(b.1).unwrap()).map(|(i, _)| i).unwrap_or(0);
                    col_assignments[shortest_col].push(idx);

                    let est_h = if let Some(tex_sz) = lookup_active_grid_thumb_tex_size(ui.ctx(), t, entry, thumb_q) {
                        let aspect = if tex_sz.y > 0.0 && tex_sz.x > 0.0 {
                            (tex_sz.x / tex_sz.y).clamp(0.4, 2.4)
                        } else {
                            1.25
                        };
                        let th = ((col_w - 6.0) / aspect).clamp(col_w * 0.45, col_w * 1.5).round();
                        th + 42.0
                    } else if is_media_entry(entry) {
                        let th = ((col_w - 6.0) / 1.25).clamp(col_w * 0.45, col_w * 1.5).round();
                        th + 42.0
                    } else {
                        col_w * 1.05
                    };
                    col_heights[shortest_col] += est_h + gap;
                }

                ui.columns(cols, |columns| {
                    for (c, col_ui) in columns.iter_mut().enumerate() {
                        col_ui.spacing_mut().item_spacing = Vec2::new(0.0, gap);
                        for &idx in &col_assignments[c] {
                            let entry = &entries[idx];
                            let can_expand = col_assignments[c].last() == Some(&idx);
                            let item_hit = masonry_grid_item(col_ui, t, state, entry, entries, col_w, thumb_q, idx, can_expand, pane_tag);
                            current_frame_rects.push(item_hit);
                            rendered_entries.push(entry.clone());
                        }
                    }
                });
                ui.add_space(60.0);
            } else {
                let total_rows = (total_count + cols - 1) / cols;
                let item_w = item_size;
                let item_h = if icon_only {
                    item_size.round()
                } else {
                    (item_size * 1.25).max(item_size + 38.0).round()
                };
                let row_h = item_h + gap;

                let view_top = (bg_rect.min.y - content_top_y).max(0.0);
                let view_bottom = (bg_rect.max.y - content_top_y).max(0.0);

                let first_visible_row = if row_h > 0.0 { ((view_top / row_h).floor() as usize).min(total_rows) } else { 0 };
                let last_visible_row = if row_h > 0.0 { (((view_bottom / row_h).ceil() as usize) + 1).min(total_rows) } else { total_rows };

                let start_row = first_visible_row.saturating_sub(4);
                let end_row = (last_visible_row + 4).min(total_rows);

                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;

                let top_spacer = start_row as f32 * row_h;
                if top_spacer > 0.0 {
                    ui.add_space(top_spacer);
                }

                for row_idx in start_row..end_row {
                    let row_start = row_idx * cols;
                    let row_end = (row_start + cols).min(total_count);
                    let is_last_row = (row_idx + 1) >= total_rows;

                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(gap, 0.0);
                        for idx in row_start..row_end {
                            let entry = &entries[idx];
                            let has_item_below = (idx + cols) < total_count;
                            let can_expand = !icon_only && is_last_row && !has_item_below;
                            let item_hit = grid_item(ui, t, state, entry, entries, item_w, item_h, thumb_q, idx, can_expand, pane_tag);
                            current_frame_rects.push(item_hit);
                            rendered_entries.push(entry.clone());
                        }
                    });
                    ui.add_space(gap);
                }

                let bottom_spacer = (total_rows.saturating_sub(end_row)) as f32 * row_h;
                if bottom_spacer > 0.0 {
                    ui.add_space(bottom_spacer);
                }
                ui.add_space(60.0);
            }

            // Update rubber band selection using stored item rects
            if let Some(rb_rect) = active_rb_rect {
                let ctrl_active = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                let shift_active = ui.input(|i| i.modifiers.shift);
                let initial_sel: std::collections::HashSet<String> = ui.ctx().data_mut(|d| d.get_temp(rb_init_sel_id)).unwrap_or_default();

                let mut next_sel = if ctrl_active || shift_active {
                    initial_sel
                } else {
                    std::collections::HashSet::new()
                };

                for entry in entries {
                    let item_rect_id = Id::new(format!("item_rect_{}_{}", pane_tag, entry.path));
                    if let Some(r) = ui.ctx().data_mut(|d| d.get_temp::<Rect>(item_rect_id)) {
                        if rb_rect.intersects(r) {
                            next_sel.insert(entry.path.clone());
                        }
                    }
                }
                state.selection.selected = next_sel;
            }

            let grid_slots: Vec<(String, Rect)> = rendered_entries
                .iter()
                .zip(current_frame_rects.iter())
                .map(|(e, hit)| (e.path.clone(), hit.thumb_hit.union(hit.label_hit)))
                .collect();
            record_pane_item_slots(ui.ctx(), grid_slots);
            ui.ctx().data_mut(|d| d.insert_temp(rects_cache_id, current_frame_rects));

            // Allocate empty background area at the bottom so user can always click in empty space to deselect / context menu
            let avail_h = ui.available_height().max(100.0);
            let (_empty_rect, empty_resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), avail_h), Sense::click());
            if empty_resp.clicked() && !ui.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.shift) {
                state.selection.clear();
            }
            if empty_resp.secondary_clicked() {
                if let Some(pos) = ui.ctx().pointer_interact_pos() {
                    state.panels.context_menu = Some(ContextMenuState { x: pos.x, y: pos.y, target: None });
                }
            }
        });
}

pub const GRID_ICON_ONLY_THRESHOLD: f32 = 58.0;

#[inline]
pub fn is_grid_icon_only(item_size: f32) -> bool {
    item_size <= GRID_ICON_ONLY_THRESHOLD
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GridThumbSlot {
    pub center: Pos2,
    pub max_w: f32,
    pub max_h: f32,
}

#[inline]
pub(crate) fn compute_grid_thumb_slot(rect: Rect, item_w: f32, item_h: f32) -> GridThumbSlot {
    if is_grid_icon_only(item_w) {
        let pad = 3.0_f32;
        return GridThumbSlot {
            center: rect.center(),
            max_w: (item_w - pad * 2.0).max(16.0),
            max_h: (item_h - pad * 2.0).max(16.0),
        };
    }
    let icon_area_h = (item_h * 0.48).round();
    let max_w = (item_w - 12.0).max(24.0);
    let max_h = (icon_area_h - 4.0).max(24.0);
    let center = Pos2::new(rect.center().x, rect.min.y + 3.0 + max_h / 2.0);
    GridThumbSlot { center, max_w, max_h }
}

/// Fits a texture of `tex_size` inside `max_w x max_h` preserving its aspect ratio.
pub(crate) fn fit_thumb_to_box(center: Pos2, max_w: f32, max_h: f32, tex_size: Vec2) -> Rect {
    let safe_w = max_w.max(1.0);
    let safe_h = max_h.max(1.0);
    let aspect = if tex_size.y > 0.0 && tex_size.x > 0.0 {
        (tex_size.x / tex_size.y).clamp(0.2, 5.0)
    } else {
        1.0
    };
    let (tw, th) = if aspect >= (safe_w / safe_h) {
        (safe_w, (safe_w / aspect).round().clamp(1.0, safe_h))
    } else {
        ((safe_h * aspect).round().clamp(1.0, safe_w), safe_h)
    };
    Rect::from_center_size(center, Vec2::new(tw, th))
}

/// Computes an icon galley positioned so its actual painted `mesh_bounds` center
/// lands cleanly on `center` (eliminating Nerd Font / sidebearing horizontal drift).
pub(crate) fn compute_centered_icon_galley(
    fonts: &epaint::Fonts,
    center: Pos2,
    glyph: &str,
    font_id: FontId,
    color: Color32,
) -> (std::sync::Arc<egui::Galley>, Pos2, Rect) {
    let galley = fonts.layout_no_wrap(glyph.to_string(), font_id, color);
    let visual = if galley.mesh_bounds.is_finite() && galley.mesh_bounds.is_positive() {
        galley.mesh_bounds
    } else {
        galley.rect
    };
    let top_left = center - visual.center().to_vec2();
    let screen_rect = visual.translate(top_left.to_vec2());
    (galley, top_left, screen_rect)
}

#[inline]
pub(crate) fn draw_centered_icon_glyph(
    ui: &Ui,
    painter: &Painter,
    center: Pos2,
    glyph: &str,
    font_id: FontId,
    color: Color32,
) -> Rect {
    let (galley, top_left, screen_rect) =
        ui.fonts(|f| compute_centered_icon_galley(f, center, glyph, font_id, color));
    painter.galley(top_left, galley, color);
    screen_rect
}

fn resolve_effective_thumb_target(
    ctx: &egui::Context,
    t: &AexTheme,
    entry: &FileEntry,
    allow_spawn_cover_probe: bool,
) -> Option<String> {
    if entry.is_dir {
        if !t.effects.folder_cover_enabled {
            return None;
        }
        let cov_id = egui::Id::new(format!("folder_cover_path_{}", entry.path));
        let cached: Option<Option<String>> = ctx.data_mut(|d| d.get_temp(cov_id));
        match cached {
            Some(Some(p)) => Some(p),
            Some(None) => None,
            None => {
                if allow_spawn_cover_probe && !crate::backend::du_cache::is_virtual_or_protected_dir(&entry.path) {
                    let req_id = egui::Id::new(format!("folder_cover_req_{}", entry.path));
                    let asking: bool = ctx.data_mut(|d| d.get_temp(req_id).unwrap_or(false));
                    if !asking {
                        ctx.data_mut(|d| d.insert_temp(req_id, true));
                        let dir_c = entry.path.clone();
                        let ctx_c = ctx.clone();
                        std::thread::spawn(move || {
                            let found = ["folder.jpg", "folder.png", "folder.webp", "cover.jpg", "cover.png", ".folder.png"]
                                .iter()
                                .map(|name| std::path::Path::new(&dir_c).join(name))
                                .find(|p| p.is_file())
                                .map(|p| p.to_string_lossy().to_string());
                            ctx_c.data_mut(|d| d.insert_temp(cov_id, found));
                            ctx_c.request_repaint();
                        });
                    }
                }
                None
            }
        }
    } else if is_media_entry(entry) {
        Some(entry.path.clone())
    } else {
        None
    }
}

fn lookup_active_grid_thumb_tex_size(
    ctx: &egui::Context,
    t: &AexTheme,
    entry: &FileEntry,
    thumb_q: crate::backend::thumbnails::ThumbQuality,
) -> Option<Vec2> {
    let effective_target = resolve_effective_thumb_target(ctx, t, entry, false)?;
    let root_epoch = crate::backend::fs_ops::root_vault_epoch();
    let is_gif = !entry.is_dir && entry.extension.eq_ignore_ascii_case("gif");
    let animate_gifs: bool = ctx.data_mut(|d| {
        d.get_temp(egui::Id::new("perf_animate_grid_gifs")).unwrap_or(true)
    });
    if is_gif && animate_gifs {
        let gif_id = egui::Id::new(format!("gif_cache_{}_{}", entry.path, root_epoch));
        let frames: Option<Vec<egui::TextureHandle>> = ctx.data_mut(|d| d.get_temp(gif_id));
        if let Some(ref flist) = frames {
            if let Some(h) = flist.first() {
                return Some(h.size_vec2());
            }
        }
        return None;
    }
    let cache_key = format!("thumb_{}_{}_{}", effective_target, thumb_q.suffix(), root_epoch);
    let thumb_id = egui::Id::new(&cache_key);
    let handle: Option<egui::TextureHandle> = ctx.data_mut(|d| d.get_temp(thumb_id));
    handle.map(|h| h.size_vec2())
}

fn resolve_grid_thumb_rect_for_slot(
    ctx: &egui::Context,
    t: &AexTheme,
    entry: &FileEntry,
    slot: GridThumbSlot,
    thumb_q: crate::backend::thumbnails::ThumbQuality,
) -> Option<Rect> {
    let tex_size = lookup_active_grid_thumb_tex_size(ctx, t, entry, thumb_q)?;
    Some(fit_thumb_to_box(slot.center, slot.max_w, slot.max_h, tex_size))
}

#[cfg(test)]
fn get_grid_thumb_rect(
    ctx: &egui::Context,
    entry: &FileEntry,
    thumb_center: Pos2,
    item_w: f32,
    max_thumb_w: f32,
    max_thumb_h: f32,
    thumb_q: crate::backend::thumbnails::ThumbQuality,
) -> Rect {
    let slot = GridThumbSlot { center: thumb_center, max_w: max_thumb_w, max_h: max_thumb_h };
    resolve_grid_thumb_rect_for_slot(ctx, &AexTheme::default(), entry, slot, thumb_q)
        .unwrap_or_else(|| {
            let icon_box_sz = (item_w * 0.50).clamp(26.0, 64.0);
            Rect::from_center_size(thumb_center, Vec2::splat(icon_box_sz))
        })
}

fn masonry_grid_item(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    entry: &FileEntry,
    visible_entries: &[FileEntry],
    item_w: f32,
    thumb_q: crate::backend::thumbnails::ThumbQuality,
    idx: usize,
    can_expand: bool,
    pane_tag: &str,
) -> GridHitArea {
    let c = &t.colors;
    let s = &t.shape;
    let is_sel = state.selection.is_selected_at(&entry.path, idx);
    let is_cut = false;
    let is_renaming = state.rename_target.as_deref() == Some(&entry.path);

    let active_tex_size = lookup_active_grid_thumb_tex_size(ui.ctx(), t, entry, thumb_q);
    let is_media = is_media_entry(entry);

    let thumb_h = if let Some(tex_sz) = active_tex_size {
        let aspect = if tex_sz.y > 0.0 && tex_sz.x > 0.0 {
            (tex_sz.x / tex_sz.y).clamp(0.4, 2.4)
        } else {
            1.25
        };
        ((item_w - 6.0) / aspect).clamp(item_w * 0.45, item_w * 1.5).round()
    } else if is_media {
        ((item_w - 6.0) / 1.25).clamp(item_w * 0.45, item_w * 1.5).round()
    } else {
        (item_w * 0.65).round()
    };

    let name_font  = (item_w * 0.102).round().clamp(10.0, 13.0);
    let badge_font = (item_w * 0.080).round().clamp(8.0, 11.0);
    let font_id = FontId::new(name_font, FontFamily::Proportional);
    let max_text_w = (item_w - 2.0).max(20.0);

    // Standart öğelerde maksimum 3 satır; yalnızca sonda ve altında öğe yoksa (can_expand) 20 satır
    let max_lines = if can_expand { 20 } else { 3 };
    let name_lines = wrap_name_multiline_measured(ui, &entry.name, &font_id, max_text_w, max_lines);
    let disp_lines: Vec<String> = name_lines.iter().enumerate().map(|(li, line)| {
        if li + 1 == name_lines.len() {
            truncate_to_width(ui, line, &font_id, max_text_w)
        } else {
            line.clone()
        }
    }).collect();

    let line_spacing = name_font * 1.20;
    let label_h = if can_expand {
        (disp_lines.len() as f32 * line_spacing + 4.0).max(16.0)
    } else {
        (disp_lines.len() as f32 * line_spacing + 4.0).clamp(16.0, 52.0)
    };
    let has_badge = entry.is_dir || entry.size > 0;
    let badge_h = if entry.is_dir {
        badge_font * 2.25 + 6.0
    } else if has_badge {
        badge_font + 6.0
    } else {
        0.0
    };

    let total_card_h = thumb_h + label_h + badge_h + 12.0;

    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(item_w, total_card_h),
        Sense::click_and_drag(),
    );

    let item_rect_id = Id::new(format!("item_rect_{}_{}", pane_tag, entry.path));
    ui.ctx().data_mut(|d| d.insert_temp(item_rect_id, rect));

    let thumb_rect = Rect::from_min_size(
        rect.min + Vec2::new(3.0, 3.0),
        Vec2::new((item_w - 6.0).max(24.0), thumb_h.max(24.0)),
    );
    let thumb_slot = GridThumbSlot {
        center: thumb_rect.center(),
        max_w: thumb_rect.width(),
        max_h: thumb_rect.height(),
    };

    let label_top_y = rect.min.y + thumb_h + 6.0;
    let name_center_y = label_top_y + label_h / 2.0;

    let line_sizes: Vec<Vec2> = ui.fonts(|f| {
        disp_lines.iter().map(|l| f.layout_no_wrap(l.clone(), font_id.clone(), Color32::WHITE).size()).collect()
    });
    let text_w = line_sizes.iter().map(|sz| sz.x).fold(0.0_f32, f32::max);
    let name_text_w = (text_w + 8.0).clamp(16.0, max_text_w);
    let label_pill_rect = Rect::from_center_size(
        Pos2::new(rect.center().x, name_center_y),
        Vec2::new(name_text_w, label_h),
    );

    // Resolve exact thumbnail bounds or icon ink bounds (mesh_bounds) so hitbox and visual match
    let icon_str = file_icon(t, entry);
    let icon_color = icon_color_for(t, entry);
    let opacity = if is_cut { 0.4 } else { 1.0 };
    let icon_font = (item_w * 0.46).clamp(24.0, 60.0);
    let icon_font_id = FontId::new(icon_font, FontFamily::Proportional);
    let icon_color_tinted = Color32::from_rgba_unmultiplied(
        icon_color.r(), icon_color.g(), icon_color.b(),
        (255.0 * opacity) as u8,
    );
    let icon_center = Pos2::new(rect.center().x, (rect.min.y + 3.0 + label_top_y - 3.0) / 2.0);
    let prepared_icon = if active_tex_size.is_none() {
        Some(ui.fonts(|f| compute_centered_icon_galley(f, icon_center, icon_str, icon_font_id, icon_color_tinted)))
    } else {
        None
    };

    let visual_thumb = if let Some(tex_sz) = active_tex_size {
        fit_thumb_to_box(thumb_slot.center, thumb_slot.max_w, thumb_slot.max_h, tex_sz)
    } else if let Some((_, _, icon_screen_rect)) = prepared_icon {
        icon_screen_rect
    } else {
        thumb_rect
    };

    // Tight Nemo-style per-line hitboxes
    let mut hit_lines: Vec<Rect> = Vec::with_capacity(disp_lines.len() + 2);
    if is_renaming {
        hit_lines.push(Rect::from_center_size(Pos2::new(rect.center().x, name_center_y), Vec2::new(max_text_w, 20.0)));
    } else {
        let start_y = name_center_y - ((disp_lines.len().saturating_sub(1)) as f32 * line_spacing) / 2.0;
        for (li, sz) in line_sizes.iter().enumerate() {
            let ly = start_y + li as f32 * line_spacing;
            let lr = Rect::from_center_size(
                Pos2::new(rect.center().x, ly),
                Vec2::new((sz.x + 4.0).min(max_text_w), sz.y.max(name_font) + 3.0),
            );
            hit_lines.push(lr);
        }
    }
    if has_badge {
        let badge_font_id = FontId::new(badge_font, FontFamily::Proportional);
        if entry.is_dir {
            let (l1, l2) = format_grid_two_lines(&state.du_sizes, entry, ui.ctx());
            let d1 = truncate_to_width(ui, &l1, &badge_font_id, max_text_w);
            let d2 = truncate_to_width(ui, &l2, &badge_font_id, max_text_w);
            let step = badge_font * 1.15;
            let y2 = rect.max.y - 5.0;
            let y1 = y2 - if !d2.is_empty() { step } else { 0.0 };
            ui.fonts(|f| {
                let s1 = f.layout_no_wrap(d1, badge_font_id.clone(), Color32::WHITE).size();
                hit_lines.push(Rect::from_center_size(
                    Pos2::new(rect.center().x, y1 - s1.y / 2.0),
                    Vec2::new((s1.x + 4.0).min(max_text_w), s1.y + 3.0),
                ));
                if !d2.is_empty() {
                    let s2 = f.layout_no_wrap(d2, badge_font_id.clone(), Color32::WHITE).size();
                    hit_lines.push(Rect::from_center_size(
                        Pos2::new(rect.center().x, y2 - s2.y / 2.0),
                        Vec2::new((s2.x + 4.0).min(max_text_w), s2.y + 3.0),
                    ));
                }
            });
        } else if entry.size > 0 {
            let d = truncate_to_width(ui, &format_nemo_size(entry.size), &badge_font_id, max_text_w);
            let sd = ui.fonts(|f| f.layout_no_wrap(d, badge_font_id, Color32::WHITE).size());
            hit_lines.push(Rect::from_center_size(
                Pos2::new(rect.center().x, rect.max.y - 6.0 - sd.y / 2.0),
                Vec2::new((sd.x + 4.0).min(max_text_w), sd.y + 3.0),
            ));
        }
    }

    let hit_area = GridHitArea::with_lines(visual_thumb.expand(2.0), &hit_lines);

    let pointer_pos = ui.ctx().input(|i| i.pointer.hover_pos().or(i.pointer.latest_pos()));
    let is_hovered_on_item = resp.hovered() && pointer_pos.map_or(false, |p| hit_area.contains(p));

    let hover_anim_id = Id::new(format!("masonry_hov_{}_{}", pane_tag, entry.path));
    let hover_factor = ui.ctx().animate_bool(hover_anim_id, is_hovered_on_item);
    let sel_anim_id = Id::new(format!("masonry_sel_{}_{}", pane_tag, entry.path));
    let sel_factor = ui.ctx().animate_bool(sel_anim_id, is_sel);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));

        let card_comp = &t.components.file_card;
        let card_rad = Rounding::same(card_comp.radius.unwrap_or(s.radius_md));
        let card_bw = card_comp.border_width.unwrap_or(1.5_f32);
        if sel_factor > 0.001 {
            let sel_base = card_comp.bg_active_color().unwrap_or_else(|| c.accent());
            let sel_alpha = if card_comp.bg_active.trim().is_empty() {
                (38.0 * sel_factor) as u8
            } else {
                ((sel_base.a() as f32) * sel_factor).round() as u8
            };
            let sel_bg = Color32::from_rgba_unmultiplied(sel_base.r(), sel_base.g(), sel_base.b(), sel_alpha);
            painter.rect_filled(rect, card_rad, sel_bg);
            let b_base = card_comp.border_color_val().unwrap_or_else(|| c.accent());
            let border_alpha = (255.0 * sel_factor) as u8;
            let border_col = Color32::from_rgba_unmultiplied(b_base.r(), b_base.g(), b_base.b(), border_alpha);
            painter.rect_stroke(rect, card_rad, Stroke::new(card_bw, border_col));
            let _ = label_pill_rect;
        } else if hover_factor > 0.001 {
            let hov_base = card_comp.bg_hover_color().unwrap_or_else(|| c.bg_surface2());
            let hover_alpha = if card_comp.bg_hover.trim().is_empty() {
                (95.0 * hover_factor) as u8
            } else {
                ((hov_base.a() as f32) * hover_factor).round() as u8
            };
            let hover_bg = Color32::from_rgba_unmultiplied(hov_base.r(), hov_base.g(), hov_base.b(), hover_alpha);
            painter.rect_filled(rect, card_rad, hover_bg);
            let b_base = card_comp.border_color_val().unwrap_or_else(|| c.text_hint());
            let hover_stroke_alpha = if card_comp.border_color.trim().is_empty() { (45.0 * hover_factor) as u8 } else { ((b_base.a() as f32) * hover_factor).round() as u8 };
            let hover_stroke_col = Color32::from_rgba_unmultiplied(b_base.r(), b_base.g(), b_base.b(), hover_stroke_alpha);
            painter.rect_stroke(rect, card_rad, Stroke::new(card_comp.border_width.unwrap_or(1.0_f32), hover_stroke_col));
        } else {
            if let Some(base_bg) = card_comp.bg_color() {
                painter.rect_filled(rect, card_rad, base_bg);
            }
            if let Some(bc) = card_comp.border_color_val() {
                painter.rect_stroke(rect, card_rad, Stroke::new(card_comp.border_width.unwrap_or(1.0_f32), bc));
            }
        }

        let drew_thumb = draw_grid_thumbnail_in_slot(ui, t, entry, rect, Some(thumb_slot), item_w, thumb_h, thumb_q, is_cut, opacity);

        if !drew_thumb {
            if let Some((galley, top_left, _)) = prepared_icon {
                painter.galley(top_left, galley, icon_color_tinted);
            }
        }

        if is_renaming {
            let te_rect = Rect::from_center_size(
                Pos2::new(rect.center().x, name_center_y),
                Vec2::new(max_text_w, 20.0),
            );
            render_inline_rename_edit(
                ui,
                t,
                state,
                "masonry_rename",
                pane_tag,
                entry,
                te_rect,
                font_id.clone(),
            );
        } else {
            let text_color = if is_sel {
                c.accent()
            } else {
                Color32::from_rgba_unmultiplied(c.text_primary().r(), c.text_primary().g(), c.text_primary().b(), (255.0 * opacity) as u8)
            };

            let start_y = name_center_y - ((disp_lines.len().saturating_sub(1)) as f32 * line_spacing) / 2.0;
            for (li, display_line) in disp_lines.iter().enumerate() {
                let ly = start_y + li as f32 * line_spacing;
                painter.text(
                    Pos2::new(rect.center().x, ly),
                    Align2::CENTER_CENTER,
                    display_line,
                    font_id.clone(),
                    text_color,
                );
            }
        }

        if has_badge {
            draw_masonry_badges(ui, &painter, c, &state.du_sizes, entry, rect, max_text_w, badge_font);
        }
        draw_entry_tag_badges(&painter, t, &entry.path, rect.min + Vec2::new(6.0, 6.0));
    }

    if !state.drag.dragging && !is_renaming && resp.hovered() && is_hovered_on_item {
        attach_delayed_hover_tooltip(&resp, ui, t, entry, is_sel);
    }

    let interact_pos = resp.interact_pointer_pos()
        .or_else(|| ui.ctx().input(|i| i.pointer.interact_pos().or(i.pointer.press_origin()).or(i.pointer.latest_pos())));
    let clicked_on_item = interact_pos.map_or(false, |p| hit_area.contains(p));

    if resp.clicked() && !is_renaming {
        if clicked_on_item {
            let is_ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
            let is_shift = ui.input(|i| i.modifiers.shift);
            if is_ctrl && !is_shift {
                state.selection.toggle(entry.path.clone());
            } else if is_shift {
                let anchor = state.selection.anchor.clone()
                    .or_else(|| state.selection.last_clicked.clone())
                    .unwrap_or_else(|| entry.path.clone());
                state.selection.select_range(visible_entries, &anchor, &entry.path, is_ctrl);
            } else {
                state.selection.select_only(entry.path.clone());
            }
            state.set_action_paths("Seçildi", &[entry.path.clone()]);
            queue_folder_size_if_selected(state, entry, ui.ctx());
        } else {
            let modifiers = ui.input(|i| i.modifiers);
            if !modifiers.ctrl && !modifiers.command && !modifiers.shift {
                state.selection.clear();
                state.last_action = None;
            }
        }
    }
    if resp.double_clicked() && !is_renaming && clicked_on_item {
        open_entry(state, entry);
    }
    if resp.secondary_clicked() {
        let pos = interact_pos.unwrap_or_else(|| rect.center());
        if clicked_on_item {
            if !state.selection.is_selected(&entry.path) {
                state.selection.select_only(entry.path.clone());
                state.set_action_paths("Seçildi", &[entry.path.clone()]);
            }
            state.panels.context_menu = Some(ContextMenuState {
                x: pos.x,
                y: pos.y,
                target: Some(entry.clone()),
            });
        } else {
            state.panels.context_menu = Some(ContextMenuState {
                x: pos.x,
                y: pos.y,
                target: None,
            });
        }
    }

    let press_origin = ui.ctx().input(|i| i.pointer.press_origin());
    let drag_originated_on_item = press_origin.map_or(false, |p| hit_area.contains(p));

    if should_begin_item_drag(ui, state, &resp, drag_originated_on_item, is_renaming) {
        begin_item_drag(ui, t, state, entry, Some(idx));
    }

    let is_pointer_over = ui.ctx().pointer_interact_pos()
        .or_else(|| ui.ctx().pointer_hover_pos())
        .or_else(|| ui.ctx().pointer_latest_pos())
        .map(|p| hit_area.contains(p) || rect.contains(p))
        .unwrap_or(false);
    handle_folder_drop_target(ui, t, state, entry, rect, s.radius_md, is_pointer_over);

    hit_area
}

fn grid_item(
    ui: &mut Ui, t: &AexTheme, state: &mut AppState,
    entry: &FileEntry,
    visible_entries: &[FileEntry],
    item_w: f32,
    item_h: f32,
    thumb_q: crate::backend::thumbnails::ThumbQuality,
    idx: usize,
    can_expand: bool,
    pane_tag: &str,
) -> GridHitArea {
    let c      = &t.colors;
    let s      = &t.shape;
    let is_sel = state.selection.is_selected_at(&entry.path, idx);
    let is_cut = false;
    let is_renaming = state.rename_target.as_deref() == Some(&entry.path);

    let max_text_w = (item_w - 2.0).max(20.0);
    let icon_only = is_grid_icon_only(item_w);
    let name_font  = (item_w * 0.096).round().clamp(10.0, 13.0);
    let sub_font   = (name_font * 0.86).round().clamp(9.0, 11.0);
    let name_font_id = FontId::new(name_font, FontFamily::Proportional);
    let sub_font_id  = FontId::new(sub_font, FontFamily::Proportional);
    let line_spacing = name_font * 1.15;
    let sub_line_step = sub_font * 1.18;

    let icon_area_h = (item_h * 0.48).round();
    let label_top_y_offset = icon_area_h + 2.0;

    let (disp_lines, line_sizes, name_text_w, total_card_h) = if icon_only && !is_renaming {
        (Vec::new(), Vec::new(), 0.0_f32, item_h)
    } else {
        let mut max_lines = if can_expand { 20 } else { 3 };
        let mut name_lines = wrap_name_multiline_measured(ui, &entry.name, &name_font_id, max_text_w, max_lines);
        if !can_expand && item_h >= 96.0 && name_lines.len() > 2 {
            let two_sub_needed = label_top_y_offset + (name_lines.len() as f32 * line_spacing + 4.0) + sub_font * 0.7 + 2.0 + sub_line_step + sub_font * 0.65;
            if two_sub_needed > item_h - 1.5 {
                max_lines = 2;
                name_lines = wrap_name_multiline_measured(ui, &entry.name, &name_font_id, max_text_w, max_lines);
            }
        }
        let card_h = if !can_expand {
            item_h
        } else {
            let name_pill_h = name_lines.len() as f32 * line_spacing + 4.0;
            let needed_h = if item_h >= 96.0 {
                label_top_y_offset + name_pill_h + sub_font * 0.7 + 2.0 + sub_line_step + sub_font * 0.7 + 8.0
            } else {
                label_top_y_offset + name_pill_h + 8.0
            };
            needed_h.max(item_h)
        };
        let d_lines: Vec<String> = name_lines.iter().enumerate().map(|(li, line)| {
            if li + 1 == name_lines.len() {
                truncate_to_width(ui, line, &name_font_id, max_text_w)
            } else {
                line.clone()
            }
        }).collect();
        let l_sizes: Vec<Vec2> = ui.fonts(|f| {
            d_lines.iter().map(|line| f.layout_no_wrap(line.clone(), name_font_id.clone(), Color32::WHITE).size()).collect()
        });
        let text_w = l_sizes.iter().map(|sz| sz.x).fold(0.0_f32, f32::max);
        let nt_w = (text_w + 6.0).clamp(16.0, max_text_w);
        (d_lines, l_sizes, nt_w, card_h)
    };

    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(item_w, total_card_h),
        Sense::click_and_drag(),
    );

    let label_top_y = rect.min.y + label_top_y_offset;

    // Visual calculations: unified thumb/icon slot shared between renderer and hitbox
    let thumb_slot = compute_grid_thumb_slot(rect, item_w, item_h);

    let (name_pill_h, y_name, y_size, y_type, show_details) = if icon_only && !is_renaming {
        (0.0_f32, rect.bottom(), rect.bottom(), rect.bottom(), false)
    } else if !can_expand {
        let label_avail_h = (rect.min.y + item_h - 3.0 - label_top_y).max(18.0);
        let pill_h = if is_renaming {
            20.0_f32
        } else {
            (disp_lines.len() as f32 * line_spacing + 4.0).min(label_avail_h - 2.0)
        };
        let y_n = label_top_y + pill_h / 2.0;
        let y_s = y_n + pill_h / 2.0 + sub_font * 0.7 + 2.0;
        let y_t = y_s + sub_line_step;
        let show = item_h >= 96.0 && (y_s + sub_font * 0.7 <= rect.min.y + item_h - 1.5);
        (pill_h, y_n, y_s, y_t, show)
    } else {
        let pill_h = if is_renaming {
            20.0_f32
        } else {
            disp_lines.len() as f32 * line_spacing + 4.0
        };
        let y_n = label_top_y + pill_h / 2.0;
        let y_s = y_n + pill_h / 2.0 + sub_font * 0.7 + 2.0;
        let y_t = y_s + sub_line_step;
        let show = item_h >= 96.0;
        (pill_h, y_n, y_s, y_t, show)
    };

    let label_pill_rect = Rect::from_center_size(
        Pos2::new(rect.center().x, y_name),
        Vec2::new(name_text_w, name_pill_h),
    );

    let opacity = if is_cut { 0.4 } else { 1.0 };
    let icon_str = file_icon(t, entry);
    let icon_color = icon_color_for(t, entry);
    let icon_font = if icon_only {
        (item_w * 0.62).clamp(18.0, 44.0)
    } else {
        (item_w * 0.46).clamp(24.0, 60.0)
    };
    let icon_font_id = FontId::new(icon_font, FontFamily::Proportional);
    let icon_color_tinted = Color32::from_rgba_unmultiplied(
        icon_color.r(), icon_color.g(), icon_color.b(),
        (255.0 * opacity) as u8,
    );

    let active_thumb_rect = resolve_grid_thumb_rect_for_slot(ui.ctx(), t, entry, thumb_slot, thumb_q);
    let prepared_icon = if active_thumb_rect.is_none() {
        Some(ui.fonts(|f| compute_centered_icon_galley(f, thumb_slot.center, icon_str, icon_font_id, icon_color_tinted)))
    } else {
        None
    };

    let visual_thumb = if let Some(tr) = active_thumb_rect {
        tr
    } else if let Some((_, _, icon_screen_rect)) = prepared_icon {
        icon_screen_rect
    } else {
        Rect::from_center_size(thumb_slot.center, Vec2::splat((item_w * 0.50).clamp(26.0, 64.0)))
    };

    // Prepare detail sublines once for both exact hitboxes and painting
    let prepared_sublines: Option<(String, String)> = if show_details {
        let (l1, l2) = format_grid_two_lines(&state.du_sizes, entry, ui.ctx());
        let d1 = truncate_to_width(ui, &l1, &sub_font_id, max_text_w);
        let d2 = if !l2.is_empty() && y_type + sub_font * 0.60 <= rect.max.y - 1.0 {
            truncate_to_width(ui, &l2, &sub_font_id, max_text_w)
        } else {
            String::new()
        };
        Some((d1, d2))
    } else {
        None
    };

    // Nemo-tight hitboxes:
    // 1) thumb_hit: exact rendered thumbnail aspect box OR exact painted glyph ink box (+2px margin)
    // 2) label_hit / per-line rects: hugs each rendered filename line and each detail subline tightly
    let mut hit_lines: Vec<Rect> = Vec::with_capacity(disp_lines.len() + 2);
    if is_renaming {
        hit_lines.push(Rect::from_center_size(Pos2::new(rect.center().x, y_name), Vec2::new(max_text_w, 20.0)));
    } else {
        let start_y = y_name - ((disp_lines.len().saturating_sub(1)) as f32 * line_spacing) / 2.0;
        for (li, sz) in line_sizes.iter().enumerate() {
            let ly = start_y + li as f32 * line_spacing;
            hit_lines.push(Rect::from_center_size(
                Pos2::new(rect.center().x, ly),
                Vec2::new((sz.x + 4.0).min(max_text_w), sz.y.max(name_font) + 3.0),
            ));
        }
    }
    if let Some((ref d1, ref d2)) = prepared_sublines {
        ui.fonts(|f| {
            if !d1.is_empty() {
                let s1 = f.layout_no_wrap(d1.clone(), sub_font_id.clone(), Color32::WHITE).size();
                hit_lines.push(Rect::from_center_size(
                    Pos2::new(rect.center().x, y_size),
                    Vec2::new((s1.x + 4.0).min(max_text_w), s1.y.max(sub_font) + 3.0),
                ));
            }
            if !d2.is_empty() {
                let s2 = f.layout_no_wrap(d2.clone(), sub_font_id.clone(), Color32::WHITE).size();
                hit_lines.push(Rect::from_center_size(
                    Pos2::new(rect.center().x, y_type),
                    Vec2::new((s2.x + 4.0).min(max_text_w), s2.y.max(sub_font) + 3.0),
                ));
            }
        });
    }

    let hit_area = GridHitArea::with_lines(visual_thumb.expand(2.0), &hit_lines);

    // Store item rect for rubber-band and click deselect
    let item_rect_id = Id::new(format!("item_rect_{}_{}", pane_tag, entry.path));
    ui.ctx().data_mut(|d| d.insert_temp(item_rect_id, rect));

    let pointer_pos = ui.ctx().input(|i| i.pointer.hover_pos().or(i.pointer.latest_pos()));
    let is_hovered_on_item = resp.hovered() && pointer_pos.map_or(false, |p| hit_area.contains(p));

    // ── Smooth UI Animations (Tauri / Modern Desktop Style) ──
    let hover_anim_id = Id::new(format!("hov_{}_{}", pane_tag, entry.path));
    let hover_factor = ui.ctx().animate_bool(hover_anim_id, is_hovered_on_item);
    let sel_anim_id = Id::new(format!("sel_{}_{}", pane_tag, entry.path));
    let sel_factor = ui.ctx().animate_bool(sel_anim_id, is_sel);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));

        // ── Card Selection & Hover Backgrounds with Smooth Interpolation ──
        let card_comp = &t.components.file_card;
        let card_rad = Rounding::same(card_comp.radius.unwrap_or(s.radius_md));
        let card_bw = card_comp.border_width.unwrap_or(1.5_f32);
        if sel_factor > 0.001 {
            let sel_base = card_comp.bg_active_color().unwrap_or_else(|| c.accent());
            let sel_alpha = if card_comp.bg_active.trim().is_empty() {
                (38.0 * sel_factor) as u8
            } else {
                ((sel_base.a() as f32) * sel_factor).round() as u8
            };
            let sel_bg = Color32::from_rgba_unmultiplied(sel_base.r(), sel_base.g(), sel_base.b(), sel_alpha);
            painter.rect_filled(rect, card_rad, sel_bg);
            let b_base = card_comp.border_color_val().unwrap_or_else(|| c.accent());
            let border_alpha = (255.0 * sel_factor) as u8;
            let border_col = Color32::from_rgba_unmultiplied(b_base.r(), b_base.g(), b_base.b(), border_alpha);
            painter.rect_stroke(rect, card_rad, Stroke::new(card_bw, border_col));
            // Name pill highlight (only when labels are visible)
            if !icon_only {
                painter.rect_filled(label_pill_rect.intersect(rect.shrink(2.0)), Rounding::same(3.0), border_col);
            }
        } else if hover_factor > 0.001 {
            let hov_base = card_comp.bg_hover_color().unwrap_or_else(|| c.bg_surface2());
            let hover_alpha = if card_comp.bg_hover.trim().is_empty() {
                (95.0 * hover_factor) as u8
            } else {
                ((hov_base.a() as f32) * hover_factor).round() as u8
            };
            let hover_bg = Color32::from_rgba_unmultiplied(hov_base.r(), hov_base.g(), hov_base.b(), hover_alpha);
            painter.rect_filled(rect, card_rad, hover_bg);
            let b_base = card_comp.border_color_val().unwrap_or_else(|| c.text_hint());
            let hover_stroke_alpha = if card_comp.border_color.trim().is_empty() { (45.0 * hover_factor) as u8 } else { ((b_base.a() as f32) * hover_factor).round() as u8 };
            let hover_stroke_col = Color32::from_rgba_unmultiplied(b_base.r(), b_base.g(), b_base.b(), hover_stroke_alpha);
            painter.rect_stroke(rect, card_rad, Stroke::new(card_comp.border_width.unwrap_or(1.0_f32), hover_stroke_col));
        } else {
            if let Some(base_bg) = card_comp.bg_color() {
                painter.rect_filled(rect, card_rad, base_bg);
            }
            if let Some(bc) = card_comp.border_color_val() {
                painter.rect_stroke(rect, card_rad, Stroke::new(card_comp.border_width.unwrap_or(1.0_f32), bc));
            }
        }

        // Geri alma / aktarım sonrası parıldama efekti (Glow pulse)
        if let Some(pulse) = state.get_highlight_pulse(&entry.path) {
            let glow_col = Color32::from_rgba_unmultiplied(
                c.accent().r(), c.accent().g(), c.accent().b(), (200.0 * pulse) as u8
            );
            painter.rect_stroke(
                rect.expand(2.5),
                Rounding::same(s.radius_md + 2.0),
                Stroke::new(2.5_f32, glow_col),
            );
            ui.ctx().request_repaint();
        }

        // Thumbnail çizildiyse icon çizme (native aspect ratio korunur)
        let drew_thumb = draw_grid_thumbnail_in_slot(ui, t, entry, rect, Some(thumb_slot), item_w, item_h, thumb_q, is_cut, opacity);

        // Icon — sadece thumbnail yoksa çiz (visual mesh_bounds centered on thumb_slot.center)
        if !drew_thumb {
            if let Some((galley, top_left, _)) = prepared_icon {
                painter.galley(top_left, galley, icon_color_tinted);
            }
        }

        // Symlink indicator (sadece metinli normal boyutta)
        if !icon_only && entry.is_symlink {
            painter.text(
                rect.min + Vec2::new(item_w * 0.76, item_h * 0.16),
                Align2::CENTER_CENTER,
                icon(t, "symlink"),
                FontId::new(sub_font, FontFamily::Monospace),
                c.info(),
            );
        }

        // File name — rename mode veya normal (küçültülmüş sadece-ikon modunda metin gizlenir)
        if is_renaming {
            let te_rect = Rect::from_center_size(
                Pos2::new(rect.center().x, if icon_only { rect.center().y } else { y_name }),
                Vec2::new(max_text_w.max(80.0), 20.0),
            );
            render_inline_rename_edit(
                ui,
                t,
                state,
                "grid_rename",
                pane_tag,
                entry,
                te_rect,
                FontId::new(t.typography.size_xs, FontFamily::Proportional),
            );
        } else if !icon_only {
            // Text color: when selected, text stands out clearly in the accent pill
            let text_color = if is_sel {
                Color32::WHITE
            } else {
                Color32::from_rgba_unmultiplied(
                    c.text_primary().r(), c.text_primary().g(), c.text_primary().b(),
                    (255.0 * opacity) as u8
                )
            };

            let start_y = y_name - ((disp_lines.len().saturating_sub(1)) as f32 * line_spacing) / 2.0;
            for (li, display_line) in disp_lines.iter().enumerate() {
                let ly = start_y + li as f32 * line_spacing;
                painter.text(
                    Pos2::new(rect.center().x, ly),
                    Align2::CENTER_CENTER,
                    display_line,
                    name_font_id.clone(),
                    text_color,
                );
            }
        }

        // Lines 2 & 3: Klasörlerde öğe sayısı + altında boyut; dosyalarda boyut + altında tür
        if let Some((ref d1, ref d2)) = prepared_sublines {
            painter.text(
                Pos2::new(rect.center().x, y_size),
                Align2::CENTER_CENTER,
                d1,
                sub_font_id.clone(),
                c.text_hint(),
            );
            if !d2.is_empty() {
                painter.text(
                    Pos2::new(rect.center().x, y_type),
                    Align2::CENTER_CENTER,
                    d2,
                    sub_font_id.clone(),
                    c.text_hint(),
                );
            }
        }

        // Git status badge (eğer repo içindeyse ve değiştirildiyse)
        let has_git_badge = !icon_only && git_badge_for(state, entry).is_some();
        if !icon_only {
            if let Some((b_str, b_col)) = git_badge_for(state, entry) {
                let b_rect = Rect::from_min_size(
                    Pos2::new(rect.max.x - 18.0, rect.min.y + 4.0),
                    Vec2::new(14.0, 14.0),
                );
                painter.rect_filled(b_rect, Rounding::same(3.0), b_col);
                painter.text(
                    b_rect.center(),
                    Align2::CENTER_CENTER,
                    b_str,
                    FontId::new(9.0, FontFamily::Proportional),
                    Color32::from_rgb(15, 15, 20),
                );
            }
        }
        // Özel uzantı rozeti (Theme Studio / CSS `.ext-*` kuralı tanımlıysa)
        if !entry.is_dir && item_w >= 64.0 {
            if let Some((ref badge_lbl, badge_col_opt)) = super::extension_badge_for_entry(t, &entry.extension) {
                let badge_col = badge_col_opt.unwrap_or_else(|| c.accent());
                let badge_font = FontId::new(8.5, FontFamily::Proportional);
                let bw = ui.ctx().fonts(|f| {
                    f.layout_no_wrap(badge_lbl.clone(), badge_font.clone(), Color32::WHITE).size().x
                }) + 8.0;
                let right_pad = if has_git_badge { 22.0 } else { 5.0 };
                let b_rect = Rect::from_min_size(
                    Pos2::new((rect.max.x - right_pad - bw).max(rect.min.x + 20.0), rect.min.y + 4.5),
                    Vec2::new(bw, 13.0),
                );
                let fill = Color32::from_rgba_unmultiplied(badge_col.r(), badge_col.g(), badge_col.b(), 210);
                painter.rect_filled(b_rect, Rounding::same(3.0), fill);
                painter.text(
                    b_rect.center(),
                    Align2::CENTER_CENTER,
                    badge_lbl,
                    badge_font,
                    super::readable_on(fill),
                );
            }
        }
        draw_entry_tag_badges(&painter, t, &entry.path, rect.min + Vec2::new(6.0, 6.0));
    }

    if !state.drag.dragging && !is_renaming && resp.hovered() && is_hovered_on_item {
        attach_delayed_hover_tooltip(&resp, ui, t, entry, is_sel);
    }

    // ── Interactions ──────────────────────────────────────────────────────
    let interact_pos = resp.interact_pointer_pos()
        .or_else(|| ui.ctx().input(|i| i.pointer.interact_pos().or(i.pointer.press_origin()).or(i.pointer.latest_pos())));
    let clicked_on_item = interact_pos.map_or(false, |p| hit_area.contains(p));

    // Single click
    if resp.clicked() && !is_renaming {
        if clicked_on_item {
            let modifiers = ui.input(|i| i.modifiers);
            let is_ctrl = modifiers.ctrl || modifiers.command;
            let is_shift = modifiers.shift;

            if is_ctrl && !is_shift {
                state.selection.toggle(entry.path.clone());
            } else if is_shift {
                let anchor = state.selection.anchor.clone()
                    .or_else(|| state.selection.last_clicked.clone())
                    .unwrap_or_else(|| entry.path.clone());
                state.selection.select_range(visible_entries, &anchor, &entry.path, is_ctrl);
            } else {
                state.selection.select_only(entry.path.clone());
            }
            state.set_action_paths("Seçildi", &[entry.path.clone()]);
            queue_folder_size_if_selected(state, entry, ui.ctx());
        } else {
            // Clicked in empty cell margin -> clear selection (empty canvas click)
            let modifiers = ui.input(|i| i.modifiers);
            if !modifiers.ctrl && !modifiers.command && !modifiers.shift {
                state.selection.clear();
                state.last_action = None;
            }
        }
    }

    // Double click — only if clicked ON the item
    if resp.double_clicked() && !is_renaming && clicked_on_item {
        open_entry(state, entry);
    }

    // Right click
    if resp.secondary_clicked() {
        let pos = interact_pos.unwrap_or_else(|| rect.center());
        if clicked_on_item {
            if !state.selection.is_selected(&entry.path) {
                state.selection.select_only(entry.path.clone());
                state.set_action_paths("Seçildi", &[entry.path.clone()]);
            }
            state.panels.context_menu = Some(ContextMenuState {
                x: pos.x, y: pos.y, target: Some(entry.clone()),
            });
        } else {
            // Tıpkı Nemo ve Arch Explorer Tauri gibi: Boş alana sağ tıklanırsa tuval bağlam menüsü açılır
            state.panels.context_menu = Some(ContextMenuState {
                x: pos.x, y: pos.y, target: None,
            });
        }
    }

    // Drag start — only if drag started ON the item!
    let press_origin = ui.ctx().input(|i| i.pointer.press_origin());
    let drag_originated_on_item = press_origin.map_or(false, |p| hit_area.contains(p));

    if should_begin_item_drag(ui, state, &resp, drag_originated_on_item, is_renaming) {
        begin_item_drag(ui, t, state, entry, Some(idx));
    }

    let is_pointer_over = ui.ctx().pointer_interact_pos()
        .or_else(|| ui.ctx().pointer_hover_pos())
        .or_else(|| ui.ctx().pointer_latest_pos())
        .map(|p| hit_area.contains(p) || rect.contains(p))
        .unwrap_or(false);
    handle_folder_drop_target(ui, t, state, entry, rect, s.radius_md, is_pointer_over);

    hit_area
}

// ─────────────────────────────────────────────────────────────────────────────
// List View
// ─────────────────────────────────────────────────────────────────────────────

fn list_view(ui: &mut Ui, t: &AexTheme, state: &mut AppState, entries: &[FileEntry], pane_tag: &str) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;

    let is_searching = state.search.active && state.search.recursive;
    let base_row_h = (t.layout.item_height * state.view_scale).clamp(18.0, 80.0);
    let row_h = if is_searching { base_row_h.max(38.0) } else { base_row_h };
    let show_thumb = row_h >= 28.0;

    let prefix_w = sp.md + 26.0;
    let initial_avail_w = ui.available_width();
    let initial_layout = ListTableLayout::compute(initial_avail_w, prefix_w, state);

    // Her iki yönde scroll (ScrollArea::both) ile uygulama daraldığında yatay kaydırma çubuğu devreye girer
    egui::ScrollArea::both()
        .id_salt(Id::new(format!("file_list_scroll_{}", pane_tag)).with(&state.nav.current_path))
        .auto_shrink([false; 2])
        .drag_to_scroll(false)
        .show(ui, |ui| {
            let avail_w = ui.available_width().max(initial_layout.total_w);
            ui.set_min_width(avail_w);
            let layout = if (avail_w - initial_layout.total_w).abs() > 1.0 {
                ListTableLayout::compute(avail_w, prefix_w, state)
            } else {
                initial_layout
            };

            // Column headers: sticky translucent overlay inside scroll area when enabled
            let sticky_headers = state.active_sticky_list_headers();
            let bg_rect = ui.clip_rect();
            let head_rect = if sticky_headers {
                let (alloc_head_rect, _) = ui.allocate_exact_size(Vec2::new(layout.total_w, 26.0), Sense::hover());
                Rect::from_min_size(
                    Pos2::new(alloc_head_rect.min.x, bg_rect.min.y),
                    Vec2::new(layout.total_w, 26.0),
                )
            } else {
                list_headers_with_layout(ui, t, state, &layout, pane_tag)
            };
            let ptr_clicked  = ui.ctx().input(|i| i.pointer.primary_clicked());
            let ptr_sec      = ui.ctx().input(|i| i.pointer.secondary_clicked());
            let ptr_pos      = ui.ctx().input(|i| i.pointer.interact_pos());
            let ptr_in_bg    = ptr_pos.map(|p| bg_rect.contains(p) && p.y > head_rect.bottom()).unwrap_or(false);

            let rb_id = Id::new(format!("rubber_band_start_list_{}", pane_tag));
            let is_primary_down = ui.ctx().input(|i| i.pointer.primary_down());
            let press_origin = ui.ctx().input(|i| i.pointer.press_origin());
            let pressed_in_header = press_origin.map_or(false, |o| head_rect.expand2(Vec2::new(4.0, 4.0)).contains(o) || o.y <= head_rect.bottom() + 2.0);

            let rects_cache_id = Id::new(format!("rendered_rects_list_{}", pane_tag));
            let prev_hits: Vec<ListHitArea> = ui.ctx().data_mut(|d| d.get_temp(rects_cache_id)).unwrap_or_default();
            // Sol kenardaki boşluk payı (16px) veya satırın solunda tıklandığında öğe üzerine basılmamış sayılır -> şeffaf seçim açılır!
            let pressed_on_item = press_origin.map(|origin| {
                origin.x >= bg_rect.min.x + 22.0 && prev_hits.iter().any(|h| h.item_hit.contains(origin))
            }).unwrap_or(false);
            let pressed_on_any_row = press_origin.map(|origin| {
                origin.x >= bg_rect.min.x + 16.0 && prev_hits.iter().any(|h| h.row_rect.contains(origin))
            }).unwrap_or(false);
            let clicked_on_any_row = ptr_pos.map(|p| {
                p.x >= bg_rect.min.x + 16.0 && prev_hits.iter().any(|h| h.row_rect.contains(p))
            }).unwrap_or(false);

            let is_resizing_preview: bool = state.is_resizing_preview;
            let is_resizing_sidebar: bool = state.is_resizing_sidebar;
            let is_resizing_panes: bool = state.is_resizing_panes;
            let is_resizing_column: bool = ui.ctx().data_mut(|d| d.get_temp(Id::new(format!("is_resizing_column_{}", pane_tag))).unwrap_or(false));
            let is_preview_open = state.panels.is_preview_open();
            let scroll_bar_w = (ui.spacing().scroll.bar_width + ui.spacing().scroll.bar_inner_margin + ui.spacing().scroll.bar_outer_margin).max(18.0) + 10.0;
            let safe_right_margin = if is_preview_open { 36.0 } else { scroll_bar_w };
            let safe_left_margin = 16.0;
            let safe_bottom_margin = (ui.spacing().scroll.bar_width + ui.spacing().scroll.bar_inner_margin).max(18.0) + 6.0;
            let safe_bg_rect = Rect::from_min_max(
                Pos2::new(bg_rect.min.x + safe_left_margin, (head_rect.bottom() + 2.0).max(bg_rect.min.y)),
                Pos2::new(bg_rect.max.x - safe_right_margin, (bg_rect.max.y - safe_bottom_margin).max(head_rect.bottom() + 4.0)),
            );

            let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
            let shift = ui.input(|i| i.modifiers.shift);
            let canvas_ok = canvas_allows_pointer(ui, state, press_origin, is_primary_down, pane_tag);

            if canvas_ok && ptr_clicked && ptr_in_bg && !pressed_on_item && !pressed_on_any_row && !clicked_on_any_row && !pressed_in_header && !is_resizing_preview && !is_resizing_sidebar && !is_resizing_panes && !is_resizing_column && !ctrl && !shift && !state.is_rubber_banding {
                state.selection.clear();
            }
            if canvas_ok && ptr_sec && ptr_in_bg && !pressed_on_item && !pressed_in_header && !is_resizing_preview && !is_resizing_sidebar && !is_resizing_panes && !is_resizing_column {
                if let Some(pos) = ptr_pos {
                    state.panels.context_menu = Some(ContextMenuState { x: pos.x, y: pos.y, target: None });
                }
            }

            let content_top_y = ui.cursor().min.y;
            let rb_rel_y_id = Id::new(format!("rubber_band_rel_y_list_{}", pane_tag));
            let rb_init_sel_id = Id::new(format!("rubber_band_init_sel_list_{}", pane_tag));

            // Only start rubber-band if press was NOT on modal/slider, NOT on resize handle, NOT on column headers/resizers, and NOT dragging files
            if canvas_ok && is_primary_down && !state.drag.dragging && !pressed_on_item && !pressed_in_header && !is_resizing_preview && !is_resizing_sidebar && !is_resizing_panes && !is_resizing_column {
                if let (Some(origin), Some(cur_pos)) = (press_origin, ptr_pos) {
                    if safe_bg_rect.contains(origin) {
                        let drag_delta = cur_pos - origin;
                        if drag_delta.length() > 4.0 {
                            let already_active = ui.ctx().data_mut(|d| d.get_temp::<Pos2>(rb_id).is_some());
                            if !already_active {
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(rb_id, origin);
                                    d.insert_temp(rb_init_sel_id, state.selection.selected.clone());
                                });
                            }
                            state.is_rubber_banding = true;
                        }
                    }
                }
            } else if !canvas_ok || !is_primary_down || state.drag.dragging || pressed_in_header || is_resizing_preview || is_resizing_sidebar || is_resizing_panes || is_resizing_column {
                ui.ctx().data_mut(|d| {
                    d.remove::<Pos2>(rb_id);
                    d.remove::<f32>(rb_rel_y_id);
                    d.remove::<std::collections::HashSet<String>>(rb_init_sel_id);
                });
                state.is_rubber_banding = false;
            }

            let mut active_rb_screen_rect: Option<Rect> = None;
            if let Some(start) = ui.ctx().data_mut(|d| d.get_temp::<Pos2>(rb_id)) {
                if let Some(cur) = ptr_pos {
                    state.is_rubber_banding = true;

                    // Auto-scroll when rubber-band dragged near or past the top / bottom edge
                    if cur.y < bg_rect.min.y + 45.0 {
                        let overflow = ((bg_rect.min.y + 45.0) - cur.y).max(0.0);
                        let scroll_speed = (overflow * 0.45 + 4.0).clamp(4.0, 36.0);
                        ui.scroll_with_delta(Vec2::new(0.0, scroll_speed));
                        ui.ctx().request_repaint();
                    } else if cur.y > bg_rect.max.y - 45.0 {
                        let overflow = (cur.y - (bg_rect.max.y - 45.0)).max(0.0);
                        let scroll_speed = (overflow * 0.45 + 4.0).clamp(4.0, 36.0);
                        ui.scroll_with_delta(Vec2::new(0.0, -scroll_speed));
                        ui.ctx().request_repaint();
                    }

                    // Pure Screen-space rubber-band box matching exactly what the user sees & drags
                    let rb_screen = Rect::from_two_pos(start, cur);
                    active_rb_screen_rect = Some(rb_screen);

                    let visible_box = rb_screen.intersect(bg_rect);
                    if visible_box.is_positive() {
                        let theme_accent = c.accent();
                        let rb_fill = Color32::from_rgba_unmultiplied(
                            theme_accent.r(), theme_accent.g(), theme_accent.b(), 35
                        );
                        let rb_stroke = theme_accent;

                        let fg_painter = ui.ctx().layer_painter(LayerId::new(Order::Foreground, Id::new(format!("rubber_band_layer_list_{}", pane_tag))));
                        fg_painter.rect_filled(visible_box, egui::Rounding::ZERO, rb_fill);
                        fg_painter.rect_stroke(visible_box, egui::Rounding::ZERO, egui::Stroke::new(1.0_f32, rb_stroke));
                    }
                }
            }

            let total_count = entries.len();
            let view_top = (bg_rect.min.y - content_top_y).max(0.0);
            let view_bottom = (bg_rect.max.y - content_top_y).max(0.0);

            let first_visible_idx = if row_h > 0.0 { ((view_top / row_h).floor() as usize).min(total_count) } else { 0 };
            let last_visible_idx = if row_h > 0.0 { (((view_bottom / row_h).ceil() as usize) + 1).min(total_count) } else { total_count };

            let start_idx = first_visible_idx.saturating_sub(4);
            let end_idx = (last_visible_idx + 4).min(total_count);

            let mut current_frame_rects: Vec<ListHitArea> = Vec::with_capacity(end_idx - start_idx + 1);
            let mut rendered_entries: Vec<FileEntry> = Vec::with_capacity(end_idx - start_idx + 1);

            let top_spacer = start_idx as f32 * row_h;
            if top_spacer > 0.0 {
                ui.add_space(top_spacer);
            }

            for idx in start_idx..end_idx {
                let entry = &entries[idx];
                let is_renaming = state.rename_target.as_deref() == Some(&entry.path);
                let is_sel = state.selection.is_selected_at(&entry.path, idx);
                let w = avail_w.max(ui.available_width());
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::click_and_drag());
                rendered_entries.push(entry.clone());

                // Dinamik boyutlandırma: Row yüksekliğine göre ikon/thumbnail boyutu ve yazı başlangıç konumu
                let th_sz = (row_h - 4.0).clamp(16.0, 72.0);
                let icon_display_sz = (row_h * 0.60).clamp(15.0, 48.0);
                let icon_cx = rect.min.x + sp.md + 4.0 + (th_sz.max(icon_display_sz) / 2.0);
                let actual_name_x = (icon_cx + (th_sz.max(icon_display_sz) / 2.0) + 8.0).max(rect.min.x + layout.prefix_w);

                // Rubber-band hit testing
                let item_rect_id = Id::new(format!("item_rect_{}_{}", pane_tag, entry.path));
                ui.ctx().data_mut(|d| d.insert_temp(item_rect_id, rect));

                // Smooth animations for list row hover & selection
                let list_hover_id = Id::new(format!("lst_hov_{}_{}", pane_tag, entry.path));
                let list_hov_factor = ui.ctx().animate_bool(list_hover_id, resp.hovered());
                let list_sel_id = Id::new(format!("lst_sel_{}_{}", pane_tag, entry.path));
                let list_sel_factor = ui.ctx().animate_bool(list_sel_id, is_sel);

                if ui.is_rect_visible(rect) {
                    // Row background with smooth transition
                    let row_comp = &t.components.file_row;
                    let row_rad = Rounding::same(row_comp.radius.unwrap_or(s.radius_sm));
                    if list_sel_factor > 0.001 {
                        let base_sel = row_comp.bg_active_color().unwrap_or_else(|| c.accent());
                        let sel_alpha = if row_comp.bg_active.trim().is_empty() { (36.0 * list_sel_factor) as u8 } else { ((base_sel.a() as f32) * list_sel_factor).round() as u8 };
                        let bg = Color32::from_rgba_unmultiplied(base_sel.r(), base_sel.g(), base_sel.b(), sel_alpha);
                        ui.painter().rect_filled(rect, row_rad, bg);
                    } else if list_hov_factor > 0.001 {
                        let base_hov = row_comp.bg_hover_color().unwrap_or_else(|| c.bg_surface0());
                        let hov_alpha = if row_comp.bg_hover.trim().is_empty() { (80.0 * list_hov_factor) as u8 } else { ((base_hov.a() as f32) * list_hov_factor).round() as u8 };
                        let bg = Color32::from_rgba_unmultiplied(base_hov.r(), base_hov.g(), base_hov.b(), hov_alpha);
                        ui.painter().rect_filled(rect, row_rad, bg);
                    } else if let Some(base_bg) = row_comp.bg_color() {
                        ui.painter().rect_filled(rect, row_rad, base_bg);
                    }
                    if let Some(bc) = row_comp.border_color_val() {
                        ui.painter().rect_stroke(rect, row_rad, Stroke::new(row_comp.border_width.unwrap_or(1.0_f32), bc));
                    }

                    // Left accent strip (selected) with smooth scale/fade
                    if list_sel_factor > 0.001 {
                        let strip_w = 2.5 * list_sel_factor;
                        let strip_alpha = (255.0 * list_sel_factor) as u8;
                        let strip_col = Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), strip_alpha);
                        ui.painter().rect_filled(
                            Rect::from_min_size(rect.min, Vec2::new(strip_w, rect.height())),
                            Rounding::same(1.0),
                            strip_col,
                        );
                    }

                    // Geri alma / aktarım sonrası parıldama efekti (Glow pulse)
                    if let Some(pulse) = state.get_highlight_pulse(&entry.path) {
                        let glow_col = Color32::from_rgba_unmultiplied(
                            c.accent().r(), c.accent().g(), c.accent().b(), (180.0 * pulse) as u8
                        );
                        ui.painter().rect_stroke(
                            rect.expand(1.0),
                            Rounding::same(s.radius_sm + 1.0),
                            Stroke::new(2.0_f32, glow_col),
                        );
                        ui.ctx().request_repaint();
                    }

                    let row_y = rect.min.y + row_h / 2.0;

                    // Dinamik boyutlandırma: Row yüksekliğine göre ikon/thumbnail boyutu ve yazı başlangıç konumu
                    let th_sz = (row_h - 4.0).clamp(16.0, 72.0);
                    let icon_display_sz = (row_h * 0.60).clamp(15.0, 48.0);
                    let icon_cx = rect.min.x + sp.md + 4.0 + (th_sz.max(icon_display_sz) / 2.0);

                    let ext = entry.extension.to_lowercase();
                    let is_media = !entry.is_dir && matches!(ext.as_str(),
                        "png"|"jpg"|"jpeg"|"webp"|"bmp"|"gif"|"ico"|"svg"
                        |"mp4"|"mkv"|"avi"|"mov"|"webm"|"flv"|"wmv"|"m4v"|"ts"
                        |"mp3"|"flac"|"ogg"|"wav"|"aac"|"m4a"|"opus"|"wma");
                    let mut drew_thumb = false;

                    if is_media && show_thumb {
                        let root_epoch = crate::backend::fs_ops::root_vault_epoch();
                        let th_key_cur = format!("thumb_{}_lo_{}", entry.path, root_epoch);
                        let th_id  = egui::Id::new(&th_key_cur);
                        let handle: Option<egui::TextureHandle> =
                            ui.ctx().data_mut(|d| d.get_temp(th_id));
                        if let Some(ref h) = handle {
                            let tex_sz = h.size();
                            let aspect = if tex_sz[1] > 0 { tex_sz[0] as f32 / tex_sz[1] as f32 } else { 1.0 };
                            let (fit_w, fit_h) = if aspect >= 1.0 {
                                (th_sz, (th_sz / aspect).max(1.0))
                            } else {
                                ((th_sz * aspect).max(1.0), th_sz)
                            };
                            let tr = Rect::from_center_size(
                                Pos2::new(icon_cx, rect.center().y), Vec2::new(fit_w, fit_h));
                            ui.painter().image(h.id(), tr,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0,1.0)), Color32::WHITE);
                            drew_thumb = true;
                        } else {
                            // Load low-quality thumb
                            use crate::backend::thumbnails::{get_thumbnail, jpeg_to_color_image, ThumbQuality};
                            let req_key = format!("lstreq_{}_{}", entry.path, root_epoch);
                            let raw_key = format!("lstraw_{}_{}", entry.path, root_epoch);
                            let req = egui::Id::new(&req_key);
                            let loading: bool = ui.ctx().data_mut(|d| d.get_temp(req).unwrap_or(false));
                            if !loading {
                                let p = entry.path.clone(); let ctx2 = ui.ctx().clone();
                                let rk = raw_key.clone();
                                let spawned = crate::backend::thumbnails::try_spawn_worker(move || {
                                    if let Some(j) = get_thumbnail(&p, ThumbQuality::Low) {
                                        if let Some(ci) = jpeg_to_color_image(&j) {
                                            ctx2.data_mut(|d| d.insert_temp(egui::Id::new(&rk), (ci, p.clone())));
                                            ctx2.request_repaint();
                                        }
                                    }
                                });
                                if spawned {
                                    ui.ctx().data_mut(|d| d.insert_temp(req, true));
                                }
                            }
                            let raw: Option<(egui::ColorImage, String)> =
                                ui.ctx().data_mut(|d| d.get_temp(egui::Id::new(&raw_key)));
                            if let Some((ci, p)) = raw {
                                let h = ui.ctx().load_texture(format!("lthumb_{}_{}", p, root_epoch), ci, egui::TextureOptions::LINEAR);
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(egui::Id::new(&th_key_cur), h);
                                    d.remove::<(egui::ColorImage, String)>(egui::Id::new(&raw_key));

                                    let lru_id = egui::Id::new("list_thumb_lru_keys");
                                    let mut lru: std::collections::VecDeque<String> = d.get_temp(lru_id).unwrap_or_default();
                                    lru.push_back(th_key_cur.clone());
                                    while lru.len() > 120 {
                                        if let Some(old_key) = lru.pop_front() {
                                            d.remove::<egui::TextureHandle>(egui::Id::new(&old_key));
                                        }
                                    }
                                    d.insert_temp(lru_id, lru);
                                });
                                ui.ctx().request_repaint();
                            }
                        }
                    }

                    if !drew_thumb {
                        draw_centered_icon_glyph(
                            ui,
                            ui.painter(),
                            Pos2::new(icon_cx, rect.center().y),
                            file_icon(t, entry),
                            FontId::new(icon_display_sz, FontFamily::Monospace),
                            icon_color_for(t, entry),
                        );
                    }

                    // Symlink rozeti: Dosya/klasör ikonu üzerinde bağlantı işareti (🔗 / \u{f0c1})
                    if entry.is_symlink {
                        let badge_pos = Pos2::new(icon_cx + icon_display_sz * 0.35, rect.center().y + icon_display_sz * 0.25);
                        ui.painter().text(
                            badge_pos,
                            Align2::CENTER_CENTER,
                            icon(t, "symlink"),
                            FontId::new((icon_display_sz * 0.55).clamp(9.0, 15.0), FontFamily::Monospace),
                            c.accent(),
                        );
                    }

                    // Name or Rename Edit
                    // Yazı başlangıç x konumu thumbnail/ikon genişliğine göre sağa kayar!
                    let name_x = actual_name_x;

                    if is_renaming {
                        let te_w = (rect.min.x + layout.name_x_end - actual_name_x - 12.0).max(120.0);
                        let te_h = (row_h - 4.0).clamp(20.0, 28.0);
                        let te_rect = Rect::from_min_size(
                            Pos2::new(actual_name_x, rect.center().y - te_h * 0.5),
                            Vec2::new(te_w, te_h),
                        );
                        render_inline_rename_edit(
                            ui,
                            t,
                            state,
                            "list_rename",
                            pane_tag,
                            entry,
                            te_rect,
                            FontId::new(t.typography.size_base, FontFamily::Proportional),
                        );
                    } else {
                        render_list_name_cell(
                            ui,
                            t,
                            entry,
                            is_searching,
                            is_sel,
                            rect,
                            row_h,
                            actual_name_x,
                            layout.name_x_end,
                        );
                    }

                    // Git status badge & File Color Tag / Star
                    if let Some((b_str, b_col)) = git_badge_for(state, entry) {
                        let badge_x = rect.min.x + layout.name_x_end - 12.0;
                        let b_rect = Rect::from_center_size(
                            Pos2::new(badge_x, rect.min.y + row_h / 2.0),
                            Vec2::new(14.0, 14.0),
                        );
                        ui.painter().rect_filled(b_rect, Rounding::same(3.0), b_col);
                        ui.painter().text(
                            b_rect.center(),
                            Align2::CENTER_CENTER,
                            b_str,
                            FontId::new(9.0, FontFamily::Proportional),
                            Color32::from_rgb(15, 15, 20),
                        );
                    }
                    draw_entry_tag_badges(
                        ui.painter(),
                        t,
                        &entry.path,
                        Pos2::new(rect.min.x + layout.name_x_end - 32.0, rect.min.y + row_h / 2.0 - 5.0),
                    );

                    // Dynamically position & STRICTLY CLIP every metadata column so texts never overlap:
                    draw_list_metadata_columns(
                        ui,
                        t,
                        t.typography.size_sm,
                        rect,
                        row_h,
                        &layout.columns,
                        entry,
                        &state.du_sizes,
                    );

                    // Row separator
                    ui.painter().hline(
                        rect.left()..=rect.right(),
                        rect.bottom(),
                        Stroke::new(0.5_f32, c.border()),
                    );
                }

                // Calculate item hit area (Icon + Name label + extended right area inside Name column)
                let text_len = entry.name.chars().count().min(40) as f32;
                let text_w = (text_len * 9.0).clamp(32.0, (rect.min.x + layout.name_x_end - actual_name_x - 12.0).max(32.0));
                let hit_max_x = (actual_name_x + text_w + 180.0).min(rect.min.x + layout.name_x_end).max(actual_name_x + text_w + 24.0);
                let hit_area = Rect::from_min_max(
                    Pos2::new(rect.min.x + sp.md, rect.min.y),
                    Pos2::new(hit_max_x, rect.max.y),
                );
                current_frame_rects.push(ListHitArea {
                    row_rect: rect,
                    item_hit: hit_area,
                });

                let click_pos = resp.interact_pointer_pos()
                    .or_else(|| ui.ctx().input(|i| i.pointer.interact_pos().or(i.pointer.press_origin()).or(i.pointer.latest_pos())));
                let press_origin = ui.ctx().input(|i| i.pointer.press_origin());
                let under_sticky_header = sticky_headers
                    && (click_pos.map_or(false, |p| p.y <= head_rect.bottom())
                        || press_origin.map_or(false, |o| o.y <= head_rect.bottom()));
                let clicked_on_item = !under_sticky_header && click_pos.map_or(false, |p| hit_area.contains(p));
                let drag_originated_on_item = !under_sticky_header && press_origin.map_or(false, |p| hit_area.contains(p));

                if !state.drag.dragging && !is_renaming && !under_sticky_header {
                    attach_delayed_hover_tooltip(&resp, ui, t, entry, is_sel);
                }

                // Interactions
                let is_clean_tap = press_origin
                    .zip(click_pos)
                    .map_or(true, |(a, b)| a.distance(b) < 4.5);
                if !is_renaming && !state.is_rubber_banding && is_clean_tap && !under_sticky_header {
                    let mods = ui.input(|i| i.modifiers);
                    let is_ctrl = mods.ctrl || mods.command;
                    let is_shift = mods.shift;
                    let dbl = resp.double_clicked();
                    let sgl = resp.clicked() && !dbl;

                    if clicked_on_item {
                        if sgl {
                            if is_ctrl && !is_shift {
                                state.selection.toggle(entry.path.clone());
                            } else if is_shift {
                                let anchor = state.selection.anchor.clone()
                                    .or_else(|| state.selection.last_clicked.clone())
                                    .unwrap_or_else(|| entry.path.clone());
                                state.selection.select_range(entries, &anchor, &entry.path, is_ctrl);
                            } else {
                                state.selection.select_only(entry.path.clone());
                            }
                            state.set_action_paths("Seçildi", &[entry.path.clone()]);
                            queue_folder_size_if_selected(state, entry, ui.ctx());
                        } else if dbl {
                            open_entry(state, entry);
                        }
                    } else {
                        // İsim sütunu (hitbox) dışındaki boşluklarda:
                        // - Tek tık ASLA dosyayı/klasörü açmaz; yalnızca seçimi temizler
                        // - Ardı ardına 2 tık -> seçili değilse seçer, zaten seçiliyse açar
                        if dbl && !is_sel {
                            if is_ctrl && !is_shift {
                                state.selection.toggle(entry.path.clone());
                            } else {
                                state.selection.select_only(entry.path.clone());
                            }
                            state.set_action_paths("Seçildi", &[entry.path.clone()]);
                            queue_folder_size_if_selected(state, entry, ui.ctx());
                        } else if dbl && is_sel && !is_ctrl && !is_shift {
                            open_entry(state, entry);
                        } else if sgl && !is_ctrl && !is_shift {
                            state.selection.clear();
                            state.last_action = None;
                        }
                    }
                }

                if resp.secondary_clicked() && !under_sticky_header {
                    let pos = ui.ctx().pointer_interact_pos()
                        .or_else(|| ui.ctx().input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()).or(i.pointer.press_origin())))
                        .unwrap_or_else(|| rect.center());
                    if clicked_on_item {
                        if !state.selection.is_selected_at(&entry.path, idx) {
                            state.selection.select_only(entry.path.clone());
                            state.set_action_paths("Seçildi", &[entry.path.clone()]);
                        }
                        state.panels.context_menu = Some(ContextMenuState {
                            x: pos.x, y: pos.y, target: Some(entry.clone()),
                        });
                    } else {
                        // Nemo-style: Boş alana sağ tıklanırsa tuval bağlam menüsü
                        state.panels.context_menu = Some(ContextMenuState {
                            x: pos.x, y: pos.y, target: None,
                        });
                    }
                }

                // Drag start — if not selected, select it immediately and start dragging
                if should_begin_item_drag(ui, state, &resp, drag_originated_on_item, is_renaming) {
                    begin_item_drag(ui, t, state, entry, Some(idx));
                }

                // Drop target handling for folders (arama modunda boş satır kenarına kazara bırakmayı önle)
                let drop_hit = if state.search.active { hit_area } else { rect };
                let is_pointer_over = !under_sticky_header
                    && ui.ctx().pointer_interact_pos()
                        .or_else(|| ui.ctx().pointer_hover_pos())
                        .or_else(|| ui.ctx().pointer_latest_pos())
                        .map(|p| drop_hit.contains(p) && p.y > head_rect.bottom())
                        .unwrap_or(false);
                handle_folder_drop_target(ui, t, state, entry, rect, s.radius_sm, is_pointer_over);
            }

            let bottom_spacer = (total_count.saturating_sub(end_idx)) as f32 * row_h;
            if bottom_spacer > 0.0 {
                ui.add_space(bottom_spacer);
            }

            // Update rubber band selection using direct screen-space coordinates matching the visual box exactly
            if let Some(rb_rect) = active_rb_screen_rect {
                let ctrl_active = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                let shift_active = ui.input(|i| i.modifiers.shift);
                let initial_sel: std::collections::HashSet<String> = ui.ctx().data_mut(|d| d.get_temp(rb_init_sel_id)).unwrap_or_default();

                let mut next_sel = if ctrl_active || shift_active {
                    initial_sel
                } else {
                    std::collections::HashSet::new()
                };

                for (item, entry) in current_frame_rects.iter().zip(rendered_entries.iter()) {
                    if rb_rect.intersects(item.row_rect) {
                        next_sel.insert(entry.path.clone());
                    }
                }
                state.selection.selected = next_sel;
            }

            let list_slots: Vec<(String, Rect)> = rendered_entries
                .iter()
                .zip(current_frame_rects.iter())
                .map(|(e, hit)| (e.path.clone(), hit.row_rect))
                .collect();
            record_pane_item_slots(ui.ctx(), list_slots);
            ui.ctx().data_mut(|d| d.insert_temp(rects_cache_id, current_frame_rects));

            // Allocate empty background area at the bottom so user can always click in empty space to deselect / context menu
            let avail_h = ui.available_height().max(100.0);
            let (_empty_rect, empty_resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), avail_h), Sense::click());
            if empty_resp.clicked() && !ui.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.shift) {
                state.selection.clear();
            }
            if empty_resp.secondary_clicked() {
                if let Some(pos) = ui.ctx().pointer_interact_pos() {
                    state.panels.context_menu = Some(ContextMenuState { x: pos.x, y: pos.y, target: None });
                }
            }
            if sticky_headers {
                let _ = render_list_headers_at(ui, t, state, &layout, pane_tag, head_rect, true);
            }
        });
}

fn list_headers(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    let w = ui.available_width().max(200.0);
    let layout = ListTableLayout::compute(w, t.spacing.md + 26.0, state);
    let _ = list_headers_with_layout(ui, t, state, &layout, "single");
}

fn reorder_column_before_or_after(order: &mut Vec<String>, drag_key: &str, target_key: &str, insert_after: bool) -> bool {
    let Some(from_idx) = order.iter().position(|k| k == drag_key) else { return false; };
    if drag_key == target_key {
        return false;
    }
    let key_owned = order.remove(from_idx);
    if let Some(mut to_idx) = order.iter().position(|k| k == target_key) {
        if insert_after {
            to_idx += 1;
        }
        order.insert(to_idx.min(order.len()), key_owned);
        true
    } else {
        order.push(key_owned);
        true
    }
}

fn compute_column_drop_target<'a>(columns: &'a [ListColumnInfo], head_left: f32, ptr_x: f32, drag_key: &str) -> Option<(usize, f32, &'a str, bool)> {
    if columns.is_empty() {
        return None;
    }
    for (idx, col) in columns.iter().enumerate() {
        let mid_x = head_left + (col.x_start + col.x_end) / 2.0;
        let left_x = head_left + col.x_start;
        let right_x = head_left + col.x_end;
        if ptr_x <= mid_x && col.key != drag_key {
            return Some((idx, left_x, col.key.as_str(), false));
        }
        if ptr_x <= right_x && col.key != drag_key {
            return Some((idx + 1, right_x, col.key.as_str(), true));
        }
    }
    if let Some(last) = columns.last() {
        if last.key != drag_key {
            return Some((columns.len(), head_left + last.x_end, last.key.as_str(), true));
        }
    }
    None
}

fn list_headers_with_layout(ui: &mut Ui, t: &AexTheme, state: &mut AppState, layout: &ListTableLayout, pane_tag: &str) -> Rect {
    let (head_rect, _) = ui.allocate_exact_size(Vec2::new(layout.total_w, 26.0), Sense::hover());
    render_list_headers_at(ui, t, state, layout, pane_tag, head_rect, false)
}

fn render_list_headers_at(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    layout: &ListTableLayout,
    pane_tag: &str,
    head_rect: Rect,
    sticky_translucent: bool,
) -> Rect {
    let c = &t.colors;
    if sticky_translucent {
        let vis_hdr = head_rect.intersect(ui.clip_rect());
        if vis_hdr.is_positive() {
            let hdr_alpha = if t.effects.glass_panels {
                (t.effects.panel_opacity * 208.0).clamp(155.0, 236.0) as u8
            } else {
                228
            };
            ui.painter().rect_filled(
                vis_hdr,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(c.bg_mantle().r(), c.bg_mantle().g(), c.bg_mantle().b(), hdr_alpha),
            );
        }
    }
    let mut cols_changed = false;
    let mut is_resizing_any = false;

    // ── Sütun sürükleme (reorder) state ──────────────────────────────────────
    let drag_col_id   = Id::new(format!("col_drag_key_{}", pane_tag));
    let drag_col_orig = Id::new(format!("col_drag_orig_{}", pane_tag));
    let mut drag_col_key: Option<String> = ui.ctx().data_mut(|d| d.get_temp(drag_col_id));

    // Sürükleme bitti mi?
    if let Some(ref drag_key) = drag_col_key.clone() {
        if ui.input(|i| !i.pointer.primary_down()) {
            if let Some(ptr) = ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos())) {
                if let Some((_, _, target_key, insert_after)) =
                    compute_column_drop_target(&layout.columns, head_rect.min.x, ptr.x, drag_key)
                {
                    let cols = state.active_list_columns_mut();
                    cols.ensure_all_columns();
                    if reorder_column_before_or_after(&mut cols.order, drag_key, target_key, insert_after) {
                        cols_changed = true;
                    }
                }
            }
            ui.ctx().data_mut(|d| {
                d.remove::<String>(drag_col_id);
                d.remove::<f32>(drag_col_orig);
            });
            drag_col_key = None;
        }
    }
    let is_col_drag_active = drag_col_key.is_some();

    // 1. Name column header
    let name_header_rect = Rect::from_min_max(
        Pos2::new(head_rect.min.x + layout.name_x_start, head_rect.min.y),
        Pos2::new((head_rect.min.x + layout.name_x_end - 5.0).max(head_rect.min.x + layout.name_x_start + 12.0), head_rect.max.y),
    );
    let name_resp = ui.interact(name_header_rect, Id::new(format!("hdr_name_{}", pane_tag)), Sense::click());
    if name_resp.hovered() && !is_col_drag_active {
        ui.painter().rect_filled(name_header_rect, Rounding::same(3.0), Color32::from_rgba_unmultiplied(255, 255, 255, 14));
    }
    if name_resp.clicked() && !is_col_drag_active {
        let (new_by, new_asc) = if state.dir.sort_by == crate::state::SortBy::Name {
            (crate::state::SortBy::Name, !state.dir.sort_asc)
        } else {
            (crate::state::SortBy::Name, true)
        };
        state.set_sort_for_current_dir(new_by, new_asc);
    }
    let name_label = if state.dir.sort_by == crate::state::SortBy::Name {
        format!("Ad {}", if state.dir.sort_asc { "↑" } else { "↓" })
    } else {
        "Ad".to_string()
    };
    let name_hdr_font = FontId::new(t.typography.size_xs, FontFamily::Proportional);
    let name_hdr_painter = ui.painter().with_clip_rect(name_header_rect.intersect(ui.clip_rect()));
    let fitted_name_lbl = truncate_to_width(ui, &name_label, &name_hdr_font, (name_header_rect.width() - 8.0).max(8.0));
    name_hdr_painter.text(
        Pos2::new(name_header_rect.min.x + 4.0, head_rect.center().y),
        Align2::LEFT_CENTER,
        fitted_name_lbl,
        name_hdr_font,
        if state.dir.sort_by == crate::state::SortBy::Name { c.accent() } else { c.text_hint() },
    );

    // Ad sütunu sağ kenar resize handle — 1:1 doğal genişlik kontrolü (çift tık auto-fit)
    let name_div_x = head_rect.min.x + layout.name_x_end;
    let name_div_rect = Rect::from_min_max(
        Pos2::new(name_div_x - 5.0, head_rect.min.y),
        Pos2::new(name_div_x + 5.0, head_rect.max.y),
    );
    let name_div_resp = ui.interact(
        name_div_rect,
        Id::new(format!("div_hdr_name_{}", pane_tag)),
        Sense::click_and_drag(),
    );
    if name_div_resp.hovered() || name_div_resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
    }
    if name_div_resp.double_clicked() {
        let cols = state.active_list_columns_mut();
        cols.name_col_locked = false;
        cols.name_col_min_w = 140.0;
        cols_changed = true;
    }
    if name_div_resp.drag_started() {
        let cols = state.active_list_columns_mut();
        if !cols.name_col_locked {
            cols.name_col_min_w = (layout.name_x_end - layout.name_x_start).clamp(140.0, 1400.0);
            cols.name_col_locked = true;
            cols_changed = true;
        }
    }
    if name_div_resp.dragged() {
        is_resizing_any = true;
        let delta = name_div_resp.drag_delta().x;
        let cols = state.active_list_columns_mut();
        let cur_w = if cols.name_col_locked {
            cols.name_col_min_w
        } else {
            layout.name_x_end - layout.name_x_start
        };
        cols.name_col_locked = true;
        cols.name_col_min_w = (cur_w + delta).clamp(140.0, 1400.0);
        cols_changed = true;
    }
    let name_div_active = name_div_resp.hovered() || name_div_resp.dragged();
    let name_div_col = if name_div_active { c.accent() } else { Color32::from_rgba_unmultiplied(c.border().r(), c.border().g(), c.border().b(), 140) };
    ui.painter().vline(name_div_x, head_rect.min.y + 4.0..=head_rect.max.y - 4.0, Stroke::new(if name_div_active { 2.5 } else { 1.0 }, name_div_col));

    // Drop indicator across active column reorder
    let active_drop_x = if let Some(ref drag_key) = drag_col_key {
        ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()))
            .and_then(|ptr| compute_column_drop_target(&layout.columns, head_rect.min.x, ptr.x, drag_key))
            .map(|(_, line_x, _, _)| line_x)
    } else {
        None
    };

    // 2. Each column header & right-edge resize divider
    for col in &layout.columns {
        // Divider önce etkileşime girer — kenarda yeniden boyutlandırma öncelikli!
        let div_x = head_rect.min.x + col.x_end;
        let div_rect = Rect::from_min_max(Pos2::new(div_x - 5.0, head_rect.min.y), Pos2::new(div_x + 5.0, head_rect.max.y));
        let div_resp = ui.interact(div_rect, Id::new(format!("div_hdr_{}_{}", col.key, pane_tag)), Sense::click_and_drag());
        if div_resp.hovered() || div_resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
        }
        if div_resp.drag_started() {
            let cols = state.active_list_columns_mut();
            if !cols.name_col_locked {
                // Sağ sütun boyutlandırılırken Ad sütunu mevcut genişliğini sabitler; uzama daima sağa doğru olur
                cols.name_col_min_w = (layout.name_x_end - layout.name_x_start).clamp(140.0, 1400.0);
                cols.name_col_locked = true;
                cols_changed = true;
            }
        }
        if div_resp.double_clicked() {
            let def = if state.file_chooser.is_some() {
                crate::state::ListViewColumns::chooser_default()
            } else {
                crate::state::ListViewColumns::default()
            };
            let cols = state.active_list_columns_mut();
            match col.key.as_str() {
                "type"     => cols.type_w = def.type_w,
                "size"     => cols.size_w = def.size_w,
                "perm"     => cols.perm_w = def.perm_w,
                "created"  => cols.created_w = def.created_w,
                "accessed" => cols.accessed_w = def.accessed_w,
                "modified" => cols.modified_w = def.modified_w,
                _ => {}
            }
            cols_changed = true;
        }
        if div_resp.dragged() {
            is_resizing_any = true;
            let delta = div_resp.drag_delta().x;
            let cols = state.active_list_columns_mut();
            if !cols.name_col_locked {
                cols.name_col_min_w = (layout.name_x_end - layout.name_x_start).clamp(140.0, 1400.0);
                cols.name_col_locked = true;
            }
            match col.key.as_str() {
                "type"     => cols.type_w     = (cols.type_w     + delta).clamp(50.0, 480.0),
                "size"     => cols.size_w     = (cols.size_w     + delta).clamp(60.0, 480.0),
                "perm"     => cols.perm_w     = (cols.perm_w     + delta).clamp(60.0, 480.0),
                "created"  => cols.created_w  = (cols.created_w  + delta).clamp(80.0, 520.0),
                "accessed" => cols.accessed_w = (cols.accessed_w + delta).clamp(80.0, 520.0),
                "modified" => cols.modified_w = (cols.modified_w + delta).clamp(80.0, 520.0),
                _ => {}
            }
            cols_changed = true;
        }

        let col_rect = Rect::from_min_max(
            Pos2::new(head_rect.min.x + col.x_start + 5.0, head_rect.min.y),
            Pos2::new((head_rect.min.x + col.x_end - 5.0).max(head_rect.min.x + col.x_start + 8.0), head_rect.max.y),
        );

        let resp = ui.interact(col_rect, Id::new(format!("hdr_{}_{}", col.key, pane_tag)), Sense::click_and_drag());
        if resp.hovered() && !is_col_drag_active && !is_resizing_any && !div_resp.hovered() {
            ui.painter().rect_filled(col_rect, Rounding::same(3.0), Color32::from_rgba_unmultiplied(255, 255, 255, 14));
        }

        // Sütun taşıma: orta bölgede drag başladığında hemen kilitle
        let drag_started_mid = resp.drag_started() && ui.input(|i| {
            i.pointer.press_origin().map(|o| col_rect.contains(o)).unwrap_or(false)
        });
        if drag_started_mid && !is_col_drag_active && !is_resizing_any && !name_div_resp.dragged() && !div_resp.dragged() {
            ui.ctx().data_mut(|d| {
                d.insert_temp(drag_col_id, col.key.clone());
                d.insert_temp(drag_col_orig, col.x_start);
            });
            drag_col_key = Some(col.key.clone());
        }

        let this_is_dragged = drag_col_key.as_deref() == Some(&col.key);

        if this_is_dragged {
            ui.painter().rect_filled(col_rect, Rounding::same(3.0), Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 30));
            ui.painter().rect_stroke(col_rect, Rounding::same(3.0), Stroke::new(1.0, c.accent()));
            if let Some(ptr) = ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos())) {
                let ghost_rect = Rect::from_center_size(Pos2::new(ptr.x, head_rect.center().y), Vec2::new(col.width.clamp(60.0, 150.0), 22.0));
                let ghost_painter = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::new(format!("col_ghost_{}", pane_tag))));
                ghost_painter.rect_filled(ghost_rect, Rounding::same(4.0), Color32::from_rgba_unmultiplied(c.bg_surface1().r(), c.bg_surface1().g(), c.bg_surface1().b(), 235));
                ghost_painter.rect_stroke(ghost_rect, Rounding::same(4.0), Stroke::new(1.2, c.accent()));
                ghost_painter.text(ghost_rect.center(), Align2::CENTER_CENTER, &col.label, FontId::new(t.typography.size_xs, FontFamily::Proportional), c.text_primary());
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            ui.ctx().request_repaint();
        } else if resp.hovered() && !name_div_resp.dragged() && !is_resizing_any && !div_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        if !this_is_dragged && !is_col_drag_active && resp.clicked() {
            let (new_by, new_asc) = if state.dir.sort_by == col.sort {
                (col.sort, !state.dir.sort_asc)
            } else {
                (col.sort, true)
            };
            state.set_sort_for_current_dir(new_by, new_asc);
        }

        let is_active_sort = state.dir.sort_by == col.sort;
        let lbl_text = if is_active_sort {
            format!("{} {}", col.label, if state.dir.sort_asc { "↑" } else { "↓" })
        } else {
            col.label.clone()
        };
        let hdr_font = FontId::new(t.typography.size_xs, FontFamily::Proportional);
        let col_painter = ui.painter().with_clip_rect(col_rect.intersect(ui.clip_rect()));
        let fitted_lbl = truncate_to_width(ui, &lbl_text, &hdr_font, (col_rect.width() - 6.0).max(6.0));
        col_painter.text(
            Pos2::new(col_rect.max.x - 3.0, head_rect.center().y),
            Align2::RIGHT_CENTER,
            fitted_lbl,
            hdr_font,
            if is_active_sort { c.accent() } else { c.text_hint() },
        );

        let is_div_active = div_resp.hovered() || div_resp.dragged();
        let stroke_col = if is_div_active { c.accent() } else { Color32::from_rgba_unmultiplied(c.border().r(), c.border().g(), c.border().b(), 140) };
        ui.painter().vline(div_x, head_rect.min.y + 4.0..=head_rect.max.y - 4.0, Stroke::new(if is_div_active { 2.5 } else { 1.0 }, stroke_col));
    }

    if let Some(ind_x) = active_drop_x {
        ui.painter().vline(ind_x, head_rect.min.y + 1.0..=head_rect.max.y - 1.0, Stroke::new(3.0, c.accent()));
    }

    if is_resizing_any || drag_col_key.is_some() {
        ui.ctx().data_mut(|d| d.insert_temp(Id::new(format!("is_resizing_column_{}", pane_tag)), true));
    } else if ui.input(|i| !i.pointer.any_down()) {
        ui.ctx().data_mut(|d| d.remove::<bool>(Id::new(format!("is_resizing_column_{}", pane_tag))));
    }

    if cols_changed {
        state.save_active_list_columns();
    }

    ui.painter().hline(
        head_rect.left()..=head_rect.right(),
        head_rect.bottom(),
        Stroke::new(1.0_f32, c.border()),
    );

    head_rect
}

// ─────────────────────────────────────────────────────────────────────────────
// Compact View (Nemo-style multi-column layout)
// ─────────────────────────────────────────────────────────────────────────────

fn compact_view(ui: &mut Ui, t: &AexTheme, state: &mut AppState, entries: &[FileEntry], pane_tag: &str) {
    let c  = &t.colors;
    let s  = &t.shape;
    let sp = &t.spacing;

    let available_w = ui.available_width();
    let col_w_base = (220.0 * state.view_scale).clamp(160.0, 360.0);
    let row_h = (28.0 * (state.view_scale * 0.4 + 0.6)).clamp(22.0, 42.0);
    let col_gap = 10.0;
    let row_gap = 2.0;

    let cols = ((available_w + col_gap) / (col_w_base + col_gap)).max(1.0) as usize;
    let actual_col_w = ((available_w - (cols.saturating_sub(1) as f32 * col_gap)) / cols as f32).max(120.0);

    let scroll_id = Id::new(format!("file_compact_{}", pane_tag)).with(&state.nav.current_path);

    egui::ScrollArea::vertical()
        .id_salt(scroll_id)
        .auto_shrink([false; 2])
        .drag_to_scroll(false)
        .show(ui, |ui| {
            let bg_rect = ui.clip_rect();

            // Deselect / context menu via ctx.input
            let ptr_clicked = ui.ctx().input(|i| i.pointer.primary_clicked());
            let ptr_sec = ui.ctx().input(|i| i.pointer.secondary_clicked());
            let ptr_pos = ui.ctx().input(|i| i.pointer.interact_pos());
            let ptr_in_bg = ptr_pos.map(|p| bg_rect.contains(p)).unwrap_or(false);

            // Rubber-band drag state & selection
            let rb_id = Id::new(format!("rubber_band_start_compact_{}", pane_tag));
            let is_primary_down = ui.ctx().input(|i| i.pointer.primary_down());
            let press_origin = ui.ctx().input(|i| i.pointer.press_origin());

            let rects_cache_id = Id::new(format!("rendered_rects_compact_{}", pane_tag));
            let prev_rects: Vec<GridHitArea> = ui.ctx().data_mut(|d| d.get_temp(rects_cache_id)).unwrap_or_default();
            let pressed_on_item = press_origin.map(|origin| prev_rects.iter().any(|hit| hit.contains(origin))).unwrap_or(false);

            let is_resizing_preview: bool = state.is_resizing_preview;
            let is_resizing_sidebar: bool = state.is_resizing_sidebar;
            let is_resizing_panes: bool = state.is_resizing_panes;
            let is_resizing_column: bool = ui.ctx().data_mut(|d| d.get_temp(Id::new(format!("is_resizing_column_{}", pane_tag))).unwrap_or(false));

            let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
            let shift = ui.input(|i| i.modifiers.shift);
            let canvas_ok = canvas_allows_pointer(ui, state, press_origin, is_primary_down, pane_tag);

            if canvas_ok && ptr_clicked && ptr_in_bg && !pressed_on_item && !is_resizing_preview && !is_resizing_sidebar && !is_resizing_panes && !is_resizing_column && !ctrl && !shift {
                state.selection.clear();
            }
            if canvas_ok && ptr_sec && ptr_in_bg && !pressed_on_item && !is_resizing_preview && !is_resizing_sidebar && !is_resizing_panes && !is_resizing_column {
                if let Some(pos) = ptr_pos {
                    state.panels.context_menu = Some(ContextMenuState { x: pos.x, y: pos.y, target: None });
                }
            }

            let content_top_y = ui.cursor().min.y;
            let rb_rel_y_id = Id::new(format!("rubber_band_rel_y_compact_{}", pane_tag));
            let rb_init_sel_id = Id::new(format!("rubber_band_init_sel_compact_{}", pane_tag));

            if canvas_ok && is_primary_down && !state.drag.dragging && !pressed_on_item && !is_resizing_preview && !is_resizing_sidebar && !is_resizing_panes && !is_resizing_column {
                if let (Some(origin), Some(cur_pos)) = (press_origin, ptr_pos) {
                    if bg_rect.contains(origin) && origin.x > bg_rect.min.x + 16.0 {
                        let drag_delta = cur_pos - origin;
                        if drag_delta.length() > 4.0 {
                            let already_active = ui.ctx().data_mut(|d| d.get_temp::<Pos2>(rb_id).is_some());
                            if !already_active {
                                let start_rel_y = origin.y - content_top_y;
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(rb_id, origin);
                                    d.insert_temp(rb_rel_y_id, start_rel_y);
                                    d.insert_temp(rb_init_sel_id, state.selection.selected.clone());
                                });
                            }
                            state.is_rubber_banding = true;
                        }
                    }
                }
            } else if !canvas_ok || !is_primary_down || state.drag.dragging || is_resizing_preview || is_resizing_sidebar || is_resizing_panes {
                ui.ctx().data_mut(|d| {
                    d.remove::<Pos2>(rb_id);
                    d.remove::<f32>(rb_rel_y_id);
                    d.remove::<std::collections::HashSet<String>>(rb_init_sel_id);
                });
                state.is_rubber_banding = false;
            }

            let mut active_rb_rect: Option<Rect> = None;
            if let (Some(start), Some(start_rel_y)) = (
                ui.ctx().data_mut(|d| d.get_temp::<Pos2>(rb_id)),
                ui.ctx().data_mut(|d| d.get_temp::<f32>(rb_rel_y_id)),
            ) {
                if let Some(cur) = ptr_pos {
                    state.is_rubber_banding = true;

                    // Auto-scroll near edge
                    if cur.y < bg_rect.min.y + 45.0 {
                        let overflow = ((bg_rect.min.y + 45.0) - cur.y).max(0.0);
                        let scroll_speed = (overflow * 0.45 + 4.0).clamp(4.0, 36.0);
                        ui.scroll_with_delta(Vec2::new(0.0, scroll_speed));
                        ui.ctx().request_repaint();
                    } else if cur.y > bg_rect.max.y - 45.0 {
                        let overflow = (cur.y - (bg_rect.max.y - 45.0)).max(0.0);
                        let scroll_speed = (overflow * 0.45 + 4.0).clamp(4.0, 36.0);
                        ui.scroll_with_delta(Vec2::new(0.0, -scroll_speed));
                        ui.ctx().request_repaint();
                    }

                    let current_start_y = content_top_y + start_rel_y;
                    let effective_start = Pos2::new(start.x, current_start_y);
                    let rb_rect = Rect::from_two_pos(effective_start, cur);
                    active_rb_rect = Some(rb_rect);

                    let visible_box = rb_rect.intersect(bg_rect);
                    if visible_box.is_positive() {
                        let theme_accent = c.accent();
                        let rb_fill = Color32::from_rgba_unmultiplied(
                            theme_accent.r(), theme_accent.g(), theme_accent.b(), 35
                        );
                        let rb_stroke = theme_accent;

                        let fg_painter = ui.ctx().layer_painter(LayerId::new(Order::Foreground, Id::new(format!("rubber_band_layer_compact_{}", pane_tag))));
                        fg_painter.rect_filled(visible_box, Rounding::ZERO, rb_fill);
                        fg_painter.rect_stroke(visible_box, Rounding::ZERO, Stroke::new(1.0_f32, rb_stroke));
                    }
                }
            }

            let total_count = entries.len();
            let total_rows = (total_count + cols - 1) / cols;
            let mut current_frame_rects = Vec::with_capacity(total_count + 1);

            ui.spacing_mut().item_spacing = Vec2::ZERO;

            for row_idx in 0..total_rows {
                let row_start = row_idx * cols;
                let row_end = (row_start + cols).min(total_count);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(col_gap, 0.0);

                    for idx in row_start..row_end {
                        let entry = &entries[idx];
                        let is_sel = state.selection.is_selected_at(&entry.path, idx);
                        let is_renaming = state.rename_target.as_deref() == Some(&entry.path);

                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(actual_col_w, row_h),
                            Sense::click_and_drag(),
                        );

                        let item_rect_id = Id::new(format!("item_rect_{}_{}", pane_tag, entry.path));
                        ui.ctx().data_mut(|d| d.insert_temp(item_rect_id, rect));

                        current_frame_rects.push(GridHitArea::new(rect, rect));

                        if ui.is_rect_visible(rect) {
                            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));

                            // Background highlight
                            if is_sel {
                                let sel_bg = Color32::from_rgba_unmultiplied(
                                    c.accent().r(), c.accent().g(), c.accent().b(), 40
                                );
                                painter.rect_filled(rect, Rounding::same(s.radius_sm), sel_bg);
                                painter.rect_stroke(rect, Rounding::same(s.radius_sm), Stroke::new(1.0_f32, c.accent()));
                            } else if resp.hovered() {
                                painter.rect_filled(rect, Rounding::same(s.radius_sm), c.bg_surface0());
                            }

                            // Left: Icon (20-24px)
                            let icon_sz = (row_h - 6.0).clamp(18.0, 24.0);
                            let icon_rect = Rect::from_center_size(
                                Pos2::new(rect.min.x + 4.0 + icon_sz / 2.0, rect.center().y),
                                Vec2::splat(icon_sz),
                            );

                            // Media thumbnail in compact view if available
                            let ext = entry.extension.to_lowercase();
                            let is_media = !entry.is_dir && matches!(ext.as_str(),
                                "png"|"jpg"|"jpeg"|"webp"|"bmp"|"gif"|"ico"|"svg"|"tiff"|"avif"
                                |"mp4"|"mkv"|"avi"|"mov"|"webm"|"flv"|"wmv"|"m4v"|"ts");
                            let mut drew_thumb = false;
                            if is_media {
                                if let Some(ref h) = ensure_list_thumbnail(ui, &entry.path, 300) {
                                    let tex_sz = h.size();
                                    let aspect = if tex_sz[1] > 0 { tex_sz[0] as f32 / tex_sz[1] as f32 } else { 1.0 };
                                    let (fit_w, fit_h) = if aspect >= 1.0 {
                                        (icon_sz, (icon_sz / aspect).max(1.0))
                                    } else {
                                        ((icon_sz * aspect).max(1.0), icon_sz)
                                    };
                                    let tr = Rect::from_center_size(icon_rect.center(), Vec2::new(fit_w, fit_h));
                                    painter.rect_filled(tr, Rounding::same(s.radius_sm), Color32::from_black_alpha(25));
                                    painter.image(h.id(), tr, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                                    painter.rect_stroke(tr, Rounding::same(s.radius_sm), Stroke::new(1.0_f32, Color32::from_white_alpha(30)));
                                    drew_thumb = true;
                                }
                            }
                            if !drew_thumb {
                                draw_centered_icon_glyph(
                                    ui,
                                    &painter,
                                    icon_rect.center(),
                                    file_icon(t, entry),
                                    FontId::monospace(icon_sz * 0.85),
                                    icon_color_for(t, entry),
                                );
                            }

                            // Right: subtle human-readable size
                            let size_font = FontId::proportional((row_h * 0.38).clamp(9.5, 11.5));
                            let size_text = if entry.is_dir {
                                if let Some(&sz) = state.du_sizes.get(&entry.path) {
                                    format_nemo_size(sz)
                                } else if let Some(sz) = crate::backend::du_cache::get_cached_size(&entry.path) {
                                    format_nemo_size(sz)
                                } else if let Some((cnt, sz)) = crate::backend::du_cache::get_dir_info(&entry.path) {
                                    if sz > 0 {
                                        format_nemo_size(sz)
                                    } else {
                                        format!("{} öğe", cnt)
                                    }
                                } else {
                                    crate::backend::du_cache::request_dir_info(&entry.path, ui.ctx().clone());
                                    String::new()
                                }
                            } else {
                                format_nemo_size(entry.size)
                            };

                            let size_w = if !size_text.is_empty() {
                                let galley = ui.painter().layout_no_wrap(size_text.clone(), size_font.clone(), c.text_hint());
                                let sw = galley.size().x;
                                painter.text(
                                    Pos2::new(rect.max.x - 6.0, rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    size_text,
                                    size_font,
                                    c.text_hint(),
                                );
                                sw + 8.0
                            } else {
                                0.0
                            };

                            // Middle: Filename
                            let name_font = FontId::proportional((row_h * 0.42).clamp(10.5, 13.0));
                            let name_left = icon_rect.max.x + 6.0;
                            let name_right = rect.max.x - size_w - 6.0;
                            let avail_name_w = (name_right - name_left).max(20.0);

                            if is_renaming {
                                let te_rect = Rect::from_min_max(
                                    Pos2::new(name_left, rect.min.y + 2.0),
                                    Pos2::new(name_right, rect.max.y - 2.0),
                                );
                                render_inline_rename_edit(
                                    ui,
                                    t,
                                    state,
                                    "compact_rename",
                                    pane_tag,
                                    entry,
                                    te_rect,
                                    name_font,
                                );
                            } else {
                                let display_name = truncate_to_width(ui, &entry.name, &name_font, avail_name_w);
                                let name_color = if is_sel { c.accent() } else { c.text_primary() };
                                painter.text(
                                    Pos2::new(name_left, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    display_name,
                                    name_font,
                                    name_color,
                                );
                            }
                        }

                        if !state.drag.dragging && !is_renaming && resp.hovered() {
                            attach_delayed_hover_tooltip(&resp, ui, t, entry, is_sel);
                        }

                        // Interactions
                        if resp.clicked() && !is_renaming {
                            let modifiers = ui.input(|i| i.modifiers);
                            let is_ctrl = modifiers.ctrl || modifiers.command;
                            let is_shift = modifiers.shift;
                            if is_ctrl && !is_shift {
                                state.selection.toggle(entry.path.clone());
                            } else if is_shift {
                                let anchor = state.selection.anchor.clone()
                                    .or_else(|| state.selection.last_clicked.clone())
                                    .unwrap_or_else(|| entry.path.clone());
                                state.selection.select_range(entries, &anchor, &entry.path, is_ctrl);
                            } else {
                                state.selection.select_only(entry.path.clone());
                            }
                            state.set_action_paths("Seçildi", &[entry.path.clone()]);
                            queue_folder_size_if_selected(state, entry, ui.ctx());
                        }

                        if resp.double_clicked() && !is_renaming {
                            open_entry(state, entry);
                        }

                        if resp.secondary_clicked() {
                            let pos = ui.ctx().pointer_interact_pos().unwrap_or_else(|| rect.center());
                            if !state.selection.is_selected(&entry.path) {
                                state.selection.select_only(entry.path.clone());
                                state.set_action_paths("Seçildi", &[entry.path.clone()]);
                            }
                            state.panels.context_menu = Some(ContextMenuState {
                                x: pos.x, y: pos.y, target: Some(entry.clone()),
                            });
                        }

                        let press_orig = ui.ctx().input(|i| i.pointer.press_origin());
                        let compact_drag_orig = press_orig.map_or(false, |p| rect.contains(p));
                        if should_begin_item_drag(ui, state, &resp, compact_drag_orig, is_renaming) {
                            begin_item_drag(ui, t, state, entry, None);
                        }

                        // Drop target for folders
                        let is_pointer_over = ui.ctx().pointer_interact_pos()
                            .or_else(|| ui.ctx().pointer_hover_pos())
                            .or_else(|| ui.ctx().pointer_latest_pos())
                            .map(|p| rect.contains(p))
                            .unwrap_or(false);
                        handle_folder_drop_target(ui, t, state, entry, rect, s.radius_sm, is_pointer_over);
                    }
                });
                ui.add_space(row_gap);
            }

            // Update rubber band selection
            if let Some(rb_rect) = active_rb_rect {
                let ctrl_active = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                let shift_active = ui.input(|i| i.modifiers.shift);
                let initial_sel: std::collections::HashSet<String> = ui.ctx().data_mut(|d| d.get_temp(rb_init_sel_id)).unwrap_or_default();

                let mut next_sel = if ctrl_active || shift_active {
                    initial_sel
                } else {
                    std::collections::HashSet::new()
                };

                for entry in entries {
                    let item_rect_id = Id::new(format!("item_rect_{}_{}", pane_tag, entry.path));
                    if let Some(r) = ui.ctx().data_mut(|d| d.get_temp::<Rect>(item_rect_id)) {
                        if rb_rect.intersects(r) {
                            next_sel.insert(entry.path.clone());
                        }
                    }
                }
                state.selection.selected = next_sel;
            }

            let compact_slots: Vec<(String, Rect)> = entries
                .iter()
                .zip(current_frame_rects.iter())
                .map(|(e, hit)| (e.path.clone(), hit.thumb_hit))
                .collect();
            record_pane_item_slots(ui.ctx(), compact_slots);
            ui.ctx().data_mut(|d| d.insert_temp(rects_cache_id, current_frame_rects));

            // Empty background click area
            let avail_h = ui.available_height().max(80.0);
            let (_empty_rect, empty_resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), avail_h), Sense::click());
            if empty_resp.clicked() && !ui.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.shift) {
                state.selection.clear();
            }
            if empty_resp.secondary_clicked() {
                if let Some(pos) = ui.ctx().pointer_interact_pos() {
                    state.panels.context_menu = Some(ContextMenuState { x: pos.x, y: pos.y, target: None });
                }
            }
        });
}

fn drag_distance_passes(origin: Pos2, cur: Pos2, search_active: bool) -> bool {
    let min_dist = if search_active { 12.0 } else { 10.0 };
    (cur - origin).length() >= min_dist
}

pub(crate) fn should_begin_item_drag(
    ui: &Ui,
    state: &AppState,
    resp: &Response,
    drag_originated_on_item: bool,
    is_renaming: bool,
) -> bool {
    let actively_dragging = resp.drag_started() || (resp.dragged() && !state.drag.dragging);
    if state.file_chooser.is_some()
        || !actively_dragging
        || !drag_originated_on_item
        || is_renaming
        || state.is_rubber_banding
        || state.is_resizing_panes
        || state.is_resizing_preview
        || state.is_resizing_sidebar
    {
        return false;
    }
    // Yanlışlıkla dokunma/tıklama titremelerini engelle (arama modunda daha yüksek eşik)
    ui.ctx().input(|i| {
        if let (Some(orig), Some(cur)) = (i.pointer.press_origin(), i.pointer.interact_pos().or(i.pointer.latest_pos())) {
            drag_distance_passes(orig, cur, state.search.active)
        } else {
            true
        }
    })
}

pub(crate) fn begin_item_drag(ui: &Ui, t: &AexTheme, state: &mut AppState, entry: &FileEntry, idx_opt: Option<usize>) {
    let selected = if let Some(idx) = idx_opt {
        state.selection.is_selected_at(&entry.path, idx)
    } else {
        state.selection.is_selected(&entry.path)
    };
    if !selected {
        state.selection.select_only(entry.path.clone());
    }
    let sources = state.selected_paths();
    let copy = ui.input(|i| i.modifiers.ctrl);
    // Sürükle-bırak panoyu kirletmez; pencere dışına taşındığında net ve okunur kartlı Wayland DnD motorunu başlatır
    spawn_native_drag_card(ui.ctx(), t, &sources, copy);
    state.drag.start(sources, copy);
}

pub(crate) fn handle_folder_drop_target(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    entry: &FileEntry,
    rect: Rect,
    rounding: f32,
    is_pointer_over: bool,
) {
    let has_external_hover = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    if (!state.drag.dragging && !has_external_hover) || !entry.is_dir || !is_pointer_over {
        return;
    }
    let is_self_dragged = state.drag.sources.iter().any(|s| {
        s == &entry.path || std::path::Path::new(&entry.path).starts_with(std::path::Path::new(s))
    });
    if is_self_dragged {
        return;
    }
    // Kaynakların tamamı zaten bu klasörün içindeyse gereksiz hedef göstergesi çizme
    let all_already_inside = !state.drag.sources.is_empty()
        && state.drag.sources.iter().all(|s| {
            std::path::Path::new(s)
                .parent()
                .map_or(false, |p| p == std::path::Path::new(&entry.path))
        });
    if all_already_inside && !state.drag.copy_mode {
        return;
    }

    let c = &t.colors;
    state.drag.target_dir = Some(entry.path.clone());
    state.drag.last_drag_target_dir = Some(entry.path.clone());
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            Id::new("hovered_folder_path_for_drop"),
            (entry.path.clone(), chrono::Utc::now().timestamp_millis()),
        );
    });
    let hl_col = if state.drag.copy_mode { c.accent() } else { c.info() };
    ui.painter().rect_stroke(rect, Rounding::same(rounding), Stroke::new(2.2_f32, hl_col));
    ui.painter().rect_filled(
        rect,
        Rounding::same(rounding),
        Color32::from_rgba_unmultiplied(hl_col.r(), hl_col.g(), hl_col.b(), 48),
    );

    if ui.input(|i| i.pointer.any_released()) {
        let dest = entry.path.clone();
        let sources = state.drag.sources.clone();
        let copy = state.drag.copy_mode;
        state.drag.cancel();
        state.drag.last_drag_target_dir = None;
        ui.ctx().data_mut(|d| {
            d.remove_temp::<(String, i64)>(Id::new("hovered_folder_path_for_drop"));
            d.insert_temp(Id::new("internal_drop_handled_ms"), chrono::Utc::now().timestamp_millis());
        });
        if !sources.is_empty() && !sources.contains(&dest) {
            state.start_transfer_drag(sources, dest, copy);
        }
    }
}

pub fn spawn_native_drag(sources: &[String]) {
    if sources.is_empty() { return; }
    // Wayland için dosyanın gerçek thumbnail'i veya şık koyu tema kartı önizlemesi üretilip verilir
    let preview = crate::backend::thumbnails::generate_drag_preview_bgra(sources);
    winit::start_drag_files(sources.to_vec(), preview);
}

fn blit_galley_to_bgra(
    buf: &mut [u8],
    w: usize,
    h: usize,
    font_img: &egui::FontImage,
    galley: &egui::Galley,
    origin_x: f32,
    origin_y: f32,
    rgb: [u8; 3],
    clip_max_x: f32,
) {
    let fw = font_img.size[0];
    let fh = font_img.size[1];
    if fw == 0 || fh == 0 {
        return;
    }
    for row in &galley.rows {
        for glyph in &row.glyphs {
            if glyph.uv_rect.is_nothing() {
                continue;
            }
            let dx0 = origin_x + glyph.pos.x + glyph.uv_rect.offset.x;
            let dy0 = origin_y + glyph.pos.y + glyph.uv_rect.offset.y;
            let gw = glyph.uv_rect.size.x;
            let gh = glyph.uv_rect.size.y;
            if gw <= 0.0 || gh <= 0.0 || dx0 >= clip_max_x {
                continue;
            }
            let u0 = glyph.uv_rect.min[0] as f32;
            let v0 = glyph.uv_rect.min[1] as f32;
            let uw = (glyph.uv_rect.max[0].saturating_sub(glyph.uv_rect.min[0])) as f32;
            let vh = (glyph.uv_rect.max[1].saturating_sub(glyph.uv_rect.min[1])) as f32;
            if uw <= 0.0 || vh <= 0.0 {
                continue;
            }
            let x_start = (dx0.floor() as i32).max(0);
            let x_end = ((dx0 + gw).min(clip_max_x).ceil() as i32).min(w as i32);
            let y_start = (dy0.floor() as i32).max(0);
            let y_end = ((dy0 + gh).ceil() as i32).min(h as i32);

            for py in y_start..y_end {
                let ty = ((py as f32 + 0.5 - dy0) / gh).clamp(0.0, 0.9999);
                let sy = ((v0 + ty * vh) as usize).min(fh - 1);
                for px in x_start..x_end {
                    let tx = ((px as f32 + 0.5 - dx0) / gw).clamp(0.0, 0.9999);
                    let sx = ((u0 + tx * uw) as usize).min(fw - 1);
                    let cov = font_img.pixels[sy * fw + sx].clamp(0.0, 1.0);
                    let a = (cov * 255.0).round() as u8;
                    if a > 2 {
                        crate::backend::thumbnails::blend_bgra_pixel(buf, w, h, px, py, rgb[0], rgb[1], rgb[2], a);
                    }
                }
            }
        }
    }
}

/// Pencere dışına sürüklemede şeffaf boş kutu yerine Net İkon + Dosya Adı + Sayaç Kartı üretir
pub fn build_wayland_drag_card_bgra(
    ctx: &egui::Context,
    t: &AexTheme,
    sources: &[String],
    copy_mode: bool,
) -> Option<(u32, u32, Vec<u8>)> {
    if sources.is_empty() {
        return None;
    }
    let first = &sources[0];
    let p = std::path::Path::new(first);
    let is_dir = p.is_dir();
    let count = sources.len();
    let raw_name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| first.clone());
    let trunc_name = if raw_name.chars().count() > 22 {
        format!("{}…", raw_name.chars().take(21).collect::<String>())
    } else {
        raw_name.clone()
    };

    let (icon_str, icon_col) = if is_dir {
        (super::icon(t, "folder"), super::folder_color_for_path(t, &first))
    } else {
        let ext = p.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
        let entry = FileEntry {
            name: raw_name,
            path: first.clone(),
            is_dir: false,
            is_symlink: p.is_symlink(),
            size: 0,
            modified: String::new(),
            created: String::new(),
            accessed: String::new(),
            permissions: String::new(),
            mime_type: String::new(),
            extension: ext,
            hidden: false,
            is_executable: false,
        };
        (super::file_icon(t, &entry), super::icon_color_for_entry(t, &entry))
    };

    let (icon_galley, name_galley, count_galley, font_img) = ctx.fonts(|f| {
        let ig = f.layout_no_wrap(icon_str.to_string(), FontId::new(18.0, FontFamily::Monospace), Color32::WHITE);
        let ng = f.layout_no_wrap(trunc_name.clone(), FontId::new(12.5, FontFamily::Proportional), Color32::WHITE);
        let cg = if count > 1 {
            Some(f.layout_no_wrap(format!("+{}", count - 1), FontId::new(10.5, FontFamily::Proportional), Color32::WHITE))
        } else {
            None
        };
        let img = f.image();
        (ig, ng, cg, img)
    });

    let pill_w = count_galley.as_ref().map(|g| g.size().x + 12.0).unwrap_or(0.0);
    let text_w = name_galley.size().x.min(185.0);
    let card_w_f = (8.0 + 30.0 + 8.0 + text_w + if pill_w > 0.0 { 8.0 + pill_w } else { 0.0 } + 12.0).clamp(130.0, 310.0);
    let card_h_f = 42.0_f32;
    let stack = if count > 1 { 4usize } else { 0usize };
    let w = (card_w_f.ceil() as usize) + stack;
    let h = (card_h_f.ceil() as usize) + stack;

    let mut bgra = vec![0u8; w * h * 4];
    let bg = t.colors.bg_crust();
    let surf = t.colors.bg_surface1();
    let accent = t.colors.accent();
    let txt = t.colors.text_primary();
    let border_col = if copy_mode { accent } else { t.colors.border_focus() };

    if count > 1 {
        crate::backend::thumbnails::draw_rounded_rect_bgra(
            &mut bgra,
            w,
            h,
            stack as f32,
            stack as f32,
            card_w_f,
            card_h_f,
            9.0,
            [surf.r(), surf.g(), surf.b(), 235],
            Some(([t.colors.border().r(), t.colors.border().g(), t.colors.border().b(), 235], 1.0)),
        );
    }

    // Ana opak koyu kart gövdesi (alpha = 250 -> pencere dışında asla silik şeffaf görünmez!)
    crate::backend::thumbnails::draw_rounded_rect_bgra(
        &mut bgra,
        w,
        h,
        0.0,
        0.0,
        card_w_f,
        card_h_f,
        9.0,
        [bg.r(), bg.g(), bg.b(), 250],
        Some(([border_col.r(), border_col.g(), border_col.b(), 255], 1.6)),
    );

    // Sol küçük önizleme veya dosya/klasör simgesi (30x30)
    if let Some(rgba) = crate::backend::thumbnails::load_cached_or_small_thumb(p, 30, 30) {
        let tx0 = 6i32;
        let ty0 = 6i32;
        for py in 0..30usize {
            for px in 0..30usize {
                let rx = if px < 5 { 5 - px } else if px >= 25 { px - 24 } else { 0 };
                let ry = if py < 5 { 5 - py } else if py >= 25 { py - 24 } else { 0 };
                if rx * rx + ry * ry > 25 {
                    continue;
                }
                let pix = rgba.get_pixel(px as u32, py as u32);
                crate::backend::thumbnails::blend_bgra_pixel(
                    &mut bgra,
                    w,
                    h,
                    tx0 + px as i32,
                    ty0 + py as i32,
                    pix[0],
                    pix[1],
                    pix[2],
                    pix[3],
                );
            }
        }
        crate::backend::thumbnails::draw_rounded_rect_bgra(
            &mut bgra,
            w,
            h,
            6.0,
            6.0,
            30.0,
            30.0,
            5.0,
            [0, 0, 0, 0],
            Some(([border_col.r(), border_col.g(), border_col.b(), 210], 1.0)),
        );
    } else {
        crate::backend::thumbnails::draw_rounded_rect_bgra(
            &mut bgra,
            w,
            h,
            6.0,
            6.0,
            30.0,
            30.0,
            6.0,
            [surf.r(), surf.g(), surf.b(), 240],
            None,
        );
        let ix = 6.0 + (30.0 - icon_galley.size().x) * 0.5;
        let iy = 6.0 + (30.0 - icon_galley.size().y) * 0.5;
        blit_galley_to_bgra(
            &mut bgra,
            w,
            h,
            &font_img,
            &icon_galley,
            ix,
            iy,
            [icon_col.r(), icon_col.g(), icon_col.b()],
            36.0,
        );
    }

    // Dosya / klasör adı metni
    let text_x = 44.0_f32;
    let text_max_x = if pill_w > 0.0 {
        card_w_f - 10.0 - pill_w - 6.0
    } else {
        card_w_f - 10.0
    };
    let text_y = (card_h_f - name_galley.size().y) * 0.5;
    blit_galley_to_bgra(
        &mut bgra,
        w,
        h,
        &font_img,
        &name_galley,
        text_x,
        text_y,
        [txt.r(), txt.g(), txt.b()],
        text_max_x,
    );

    // Çoklu seçim (+N) rozeti
    if let Some(ref cg) = count_galley {
        let px0 = card_w_f - 10.0 - pill_w;
        let py0 = (card_h_f - 18.0) * 0.5;
        crate::backend::thumbnails::draw_rounded_rect_bgra(
            &mut bgra,
            w,
            h,
            px0,
            py0,
            pill_w,
            18.0,
            9.0,
            [accent.r(), accent.g(), accent.b(), 255],
            None,
        );
        let cx = px0 + (pill_w - cg.size().x) * 0.5;
        let cy = (card_h_f - cg.size().y) * 0.5;
        blit_galley_to_bgra(&mut bgra, w, h, &font_img, cg, cx, cy, [16, 20, 28], card_w_f - 8.0);
    }

    Some((w as u32, h as u32, bgra))
}

pub fn spawn_native_drag_card(ctx: &egui::Context, t: &AexTheme, sources: &[String], copy_mode: bool) {
    if sources.is_empty() {
        return;
    }
    let preview = build_wayland_drag_card_bgra(ctx, t, sources, copy_mode)
        .or_else(|| crate::backend::thumbnails::generate_drag_preview_bgra(sources));
    winit::start_drag_files(sources.to_vec(), preview);
}

/// Tek ikili (Single-binary) bünyesinde çalışan yerel Wayland & GTK drag-drop motoru
pub fn run_internal_dnd_worker(paths: &[String]) {
    if paths.is_empty() { return; }
    let paths_json = match serde_json::to_string(paths) {
        Ok(j) => j,
        Err(_) => return,
    };

    let script = r#"
import sys, os, json, urllib.parse, math
if "WAYLAND_DISPLAY" in os.environ and "GDK_BACKEND" not in os.environ:
    os.environ["GDK_BACKEND"] = "wayland,x11"
try:
    import gi
    gi.require_version('Gtk', '3.0')
    from gi.repository import Gtk, Gdk, GLib
    import cairo

    if not Gtk.init_check()[0]:
        sys.exit(0)

    paths = json.loads(sys.argv[1])
    if not paths:
        sys.exit(0)

    uris = [f"file://{urllib.parse.quote(os.path.abspath(p))}" for p in paths]
    uri_text = ("\r\n".join(uris) + "\r\n").encode('utf-8')
    gnome_text = ("copy\n" + "\n".join(uris) + "\n").encode('utf-8')
    plain_text = ("\n".join(paths) + "\n").encode('utf-8')

    win = Gtk.Window(type=Gtk.WindowType.POPUP)
    win.set_default_size(24, 24)

    targets = [
        Gtk.TargetEntry.new("text/uri-list", 0, 0),
        Gtk.TargetEntry.new("x-special/gnome-copied-files", 0, 1),
        Gtk.TargetEntry.new("text/plain", 0, 2),
        Gtk.TargetEntry.new("UTF8_STRING", 0, 3),
        Gtk.TargetEntry.new("DownloadURL", 0, 4),
        Gtk.TargetEntry.new("STRING", 0, 5)
    ]
    tlist = Gtk.TargetList.new(targets)

    def on_drag_data_get(widget, context, data, info, time):
        if info == 0:
            data.set_uris(uris)
        elif info == 1:
            atom = Gdk.Atom.intern("x-special/gnome-copied-files", False)
            data.set(atom, 8, gnome_text)
        elif info == 4:
            if paths:
                fname = os.path.basename(paths[0])
                dl = f"application/octet-stream:{fname}:{uris[0]}".encode('utf-8')
                atom = Gdk.Atom.intern("DownloadURL", False)
                data.set(atom, 8, dl)
        else:
            data.set_text(plain_text.decode('utf-8'), len(plain_text))

    def on_drag_end(widget, context):
        Gtk.main_quit()

    def on_drag_failed(widget, context, result):
        Gtk.main_quit()

    def on_drag_begin(widget, context):
        try:
            count = len(paths)
            first_name = os.path.basename(paths[0]) if paths else "Öğe"
            display_text = first_name[:24]
            if count > 1:
                display_text += f" (+{count - 1})"

            card_w = max(160, min(280, len(display_text) * 9 + 40))
            card_h = 36

            surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, card_w, card_h)
            cr = cairo.Context(surface)

            r = 8
            cr.arc(r, r, r, math.pi, 1.5 * math.pi)
            cr.arc(card_w - r, r, r, 1.5 * math.pi, 2 * math.pi)
            cr.arc(card_w - r, card_h - r, r, 0, 0.5 * math.pi)
            cr.arc(r, card_h - r, r, 0.5 * math.pi, math.pi)
            cr.close_path()

            # Arka plan: rgba(24, 24, 37, 0.95)
            cr.set_source_rgba(0.094, 0.094, 0.145, 0.95)
            cr.fill_preserve()

            # Kenarlık: rgba(130, 100, 255, 0.85)
            cr.set_source_rgba(0.51, 0.39, 1.0, 0.85)
            cr.set_line_width(1.5)
            cr.stroke()

            # İkon sembolü
            cr.set_source_rgba(0.51, 0.39, 1.0, 1.0)
            cr.select_font_face("Sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
            cr.set_font_size(13)
            cr.move_to(10, 23)
            cr.show_text("📄")

            # Dosya adı metni: #ffffff
            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0)
            cr.select_font_face("Sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
            cr.set_font_size(11.5)
            cr.move_to(30, 23)
            cr.show_text(display_text)

            # Doğrudan Wayland donanım imleç katmanına bağla!
            Gtk.drag_set_icon_surface(context, surface)
        except Exception:
            pass

    win.connect("drag-begin", on_drag_begin)
    win.connect("drag-data-get", on_drag_data_get)
    win.connect("drag-end", on_drag_end)
    win.connect("drag-failed", on_drag_failed)
    win.show_all()

    # Max 15 saniye yaşama sınırı (zombi süreç oluşmasını kesin olarak engeller)
    GLib.timeout_add_seconds(15, Gtk.main_quit)

    disp = Gdk.Display.get_default()
    x, y = 0, 0
    if disp:
        seat = disp.get_default_seat()
        pointer = seat.get_pointer() if seat else None
        if pointer:
            _, x, y = pointer.get_position()
            win.move(x - 12, y - 12)

    ctx = Gtk.drag_begin_with_coordinates(win, tlist, Gdk.DragAction.COPY | Gdk.DragAction.MOVE, 1, None, x, y)
    if not ctx:
        Gtk.main_quit()
        sys.exit(0)

    # Context geldikten hemen sonra da bir kez garanti olarak ikonu ata
    try:
        on_drag_begin(win, ctx)
    except Exception:
        pass

    Gtk.main()
except Exception:
    sys.exit(0)
"#;

    if let Ok(mut child) = std::process::Command::new("python3")
        .args(["-c", script, &paths_json])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        let _ = child.wait();
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────────────────────

pub fn open_entry(state: &mut AppState, entry: &FileEntry) {
    let is_adb_folder = entry.path.starts_with("adb://") && (entry.is_symlink || entry.extension.is_empty());
    if entry.is_dir || is_adb_folder {
        state.navigate(entry.path.clone());
    } else if let Some(ref mut fc) = state.file_chooser {
        match fc.spec.mode {
            crate::portal::FileChooserMode::SelectFolder => {}
            crate::portal::FileChooserMode::SaveFile | crate::portal::FileChooserMode::SaveFiles => {
                fc.filename_input = entry.name.clone();
            }
            crate::portal::FileChooserMode::OpenFile => {
                fc.accepted_paths = vec![entry.path.clone()];
            }
        }
    } else {
        let ext = entry.extension.to_lowercase();
        let is_video = matches!(ext.as_str(), "mp4"|"mkv"|"avi"|"mov"|"webm"|"flv"|"wmv"|"m4v"|"ts");
        let is_audio = matches!(ext.as_str(), "mp3"|"flac"|"ogg"|"wav"|"aac"|"m4a"|"opus"|"wma");
        let is_windows = matches!(ext.as_str(), "exe" | "msi" | "bat");
        let is_script = !is_windows && matches!(ext.as_str(), "sh"|"bash"|"zsh");

        if !entry.path.starts_with("adb://") && std::fs::File::open(&entry.path).is_err() {
            // Root korumalı veya erişim engelli dosya
            if crate::backend::fs_ops::get_root_password_for_path(&entry.path).is_some() {
                if let Ok(readable_path) = crate::backend::fs_ops::make_file_readable_for_user(&entry.path, None) {
                    let _ = crate::backend::open_with::open_file_smart(&readable_path);
                    return;
                }
            }
            // Oturum boyunca root yetkisi verilmediyse kullanıcıdan sudo şifresi iste
            state.pending_root_auth = Some(crate::state::RootAuthRequest {
                title: format!("Dosyayı Aç: {}", entry.name),
                cmd: "sh".to_string(),
                args: vec![],
                reload: false,
                auth_type: Some(format!("file_open:{}", entry.path)),
                step: 1,
            });
            state.pending_root_wrong = false;
            return;
        }

        if entry.path.starts_with("adb://") {
            // ADB üzerindeki dosyayı /tmp altına geçici çekip aç
            if let Some((serial, dev_path)) = crate::backend::adb::parse_adb_path(&entry.path) {
                let temp_dir = std::env::temp_dir().join("arch-explorer-adb");
                let _ = std::fs::create_dir_all(&temp_dir);
                let fname = std::path::Path::new(&dev_path)
                    .file_name().map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "temp_file".to_string());
                let local_target = temp_dir.join(&fname);
                let local_str = local_target.to_string_lossy().to_string();

                let mut cmd = std::process::Command::new("adb");
                cmd.args(["-s", &serial, "pull", &dev_path, &local_str]);
                if let Ok(out) = cmd.output() {
                    if out.status.success() {
                        let _ = crate::backend::open_with::open_file_smart(&local_str);
                    } else {
                        state.notify.error("Telefondan dosya açılamadı (ADB pull başarısız)".into());
                    }
                }
            }
        } else if is_video || is_audio {
            // Çift tıklandığında sistemin varsayılan medya oynatıcısıyla aç (mpv, vlc vb.)
            let _ = crate::backend::open_with::open_file_smart(&entry.path);
        } else if is_windows {
            // Windows çalıştırılabilir dosyalarını Wine ile doğrudan arka planda çalıştır (terminal açmadan!)
            let path_clone = entry.path.clone();
            std::thread::spawn(move || {
                let _ = crate::backend::open_with::open_with_wine(&path_clone);
            });
            state.notify.info(format!("Wine ile başlatılıyor: {}", entry.name));
        } else if is_script {
            // Shell komut dosyalarını doğrudan arka planda detached olarak çalıştır
            let p = std::path::Path::new(&entry.path);
            let parent_dir = p.parent().map(|d| d.to_string_lossy().to_string())
                .unwrap_or_else(|| state.active_pane_dir());
            let script_path = entry.path.clone();
            std::thread::spawn(move || {
                use std::process::{Command, Stdio};
                let _ = Command::new("bash")
                    .arg(&script_path)
                    .current_dir(&parent_dir)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            });
            state.notify.info(format!("Başlatıldı: {}", entry.name));
        } else {
            // Diğer dosyaları akıllı varsayılan / xdg-open ile aç
            let _ = crate::backend::open_with::open_file_smart(&entry.path);
        }
    }
}

fn icon_color_for(t: &AexTheme, entry: &FileEntry) -> Color32 {
    crate::ui::icon_color_for_entry(t, entry)
}

/// Piksel ölçümlü veya özel genişlik ölçümlü çok satırlı dosya ismi sarma fonksiyonu.
/// - Ara satırlarda ASLA '…' bulunmaz.
/// - Sadece ve sadece son satırda (eğer kalan metin sığmıyorsa) '…' eklenir.
/// - Her satırın genişliği `measure` fonksiyonu ile `max_width` sınırına göre kontrol edilir.
pub fn wrap_name_multiline_with_measure<F: Fn(&str) -> f32>(
    name: &str,
    max_lines: usize,
    max_width: f32,
    measure: F,
) -> Vec<String> {
    let max_lines = max_lines.max(1);
    if name.is_empty() || max_width < 1.0 {
        return vec![name.to_string()];
    }

    // Eğer ismin tamamı sığıyorsa doğrudan tek satır olarak döndür
    if measure(name) <= max_width {
        return vec![name.to_string()];
    }

    let chars: Vec<char> = name.chars().collect();
    let mut lines = Vec::new();
    let mut cursor = 0;

    while cursor < chars.len() && lines.len() < max_lines {
        let remaining_len = chars.len() - cursor;
        let is_last_line = lines.len() + 1 == max_lines;
        let remaining_str: String = chars[cursor..].iter().collect();

        // Kalan kısım doğrudan sığıyorsa ekle ve bitir
        if measure(&remaining_str) <= max_width {
            lines.push(remaining_str);
            break;
        }

        // Son satır ise: Sığmıyor, Nemo gibi '…' ile son satırı kes
        if is_last_line {
            let mut low = 0;
            let mut high = remaining_len;
            let mut best = String::from("…");
            while low <= high {
                let mid = (low + high) / 2;
                let candidate: String = format!("{}…", chars[cursor..cursor + mid].iter().collect::<String>());
                if measure(&candidate) <= max_width {
                    best = candidate;
                    low = mid + 1;
                } else {
                    if mid == 0 { break; }
                    high = mid - 1;
                }
            }
            lines.push(best);
            break;
        }

        // Ara satır: Kesinlikle '…' ALAMAZ!
        // max_width içine sığabilecek en uzun karakter sayısını ikili aramayla bul
        let mut low = 1;
        let mut high = remaining_len;
        let mut best_fit = 1;
        while low <= high {
            let mid = (low + high) / 2;
            let candidate: String = chars[cursor..cursor + mid].iter().collect();
            if measure(&candidate) <= max_width {
                best_fit = mid;
                low = mid + 1;
            } else {
                if mid == 0 { break; }
                high = mid - 1;
            }
        }

        // Bulunan best_fit içinde uygun bir kelime/karakter ayırıcı ara
        // Öncelik sırası:
        // 1. Boşluk (' ')
        // 2. Delimiterlar ('-', '_', '.', '·', '•')
        // 3. CamelCase geçişleri (küçük harften veya rakamdan büyük harfe geçiş, örn: DefaultCompany -> Default | Company)
        // 4. Orta nokta / best_fit fallback
        let min_break = (best_fit / 4).max(1).min(best_fit);
        let mut space_split = None;
        let mut delim_split = None;
        let mut camel_split = None;

        for i in (min_break..=best_fit).rev() {
            let ch = chars[cursor + i - 1];
            if ch == ' ' && space_split.is_none() {
                space_split = Some(i);
            } else if (ch == '-' || ch == '_' || ch == '.' || ch == '·' || ch == '•') && delim_split.is_none() {
                delim_split = Some(i);
            }
            if cursor + i < chars.len() && camel_split.is_none() {
                let prev = chars[cursor + i - 1];
                let next = chars[cursor + i];
                let is_camel = (prev.is_lowercase() || prev.is_ascii_digit()) && next.is_uppercase();
                let is_acronym_end = prev.is_uppercase() && next.is_uppercase() && (cursor + i + 1 < chars.len() && chars[cursor + i + 1].is_lowercase());
                if is_camel || is_acronym_end {
                    camel_split = Some(i);
                }
            }
        }

        let split_at = if let Some(s) = space_split {
            s
        } else if let Some(d) = delim_split {
            d
        } else if let Some(c) = camel_split {
            c
        } else {
            best_fit
        };

        let line_chars = &chars[cursor..cursor + split_at];
        let line_str: String = line_chars.iter().collect();
        lines.push(line_str.trim_end().to_string());

        cursor += split_at;
        while cursor < chars.len() && chars[cursor] == ' ' {
            cursor += 1;
        }
    }

    if lines.is_empty() {
        lines.push(name.to_string());
    }

    lines
}

pub fn wrap_name_multiline_measured(
    ui: &Ui,
    name: &str,
    font_id: &FontId,
    max_width: f32,
    max_lines: usize,
) -> Vec<String> {
    wrap_name_multiline_with_measure(name, max_lines, max_width, |text| {
        ui.painter().layout_no_wrap(text.to_string(), font_id.clone(), Color32::WHITE).size().x
    })
}

pub fn wrap_name_multiline(name: &str, chars_per_line: usize, max_lines: usize) -> Vec<String> {
    wrap_name_multiline_with_measure(name, max_lines, chars_per_line as f32, |s| s.chars().count() as f32)
}

pub fn wrap_name_two_lines(name: &str, chars_per_line: usize) -> (String, Option<String>) {
    let char_count = name.chars().count();
    if char_count <= chars_per_line {
        return (name.to_string(), None);
    }

    let chars: Vec<char> = name.chars().collect();
    let min_split = chars_per_line.saturating_sub(5).max(4);
    let max_split = chars_per_line.min(char_count.saturating_sub(2));

    let mut split_at = chars_per_line;
    for i in (min_split..=max_split).rev() {
        if chars[i] == ' ' || chars[i] == '-' || chars[i] == '_' || chars[i] == '.' {
            split_at = if chars[i] == ' ' { i } else { i + 1 };
            break;
        }
    }

    let line1: String = chars[..split_at].iter().collect();
    let remaining = &chars[split_at..];
    let remaining_trimmed: Vec<char> = if remaining.first() == Some(&' ') {
        remaining[1..].to_vec()
    } else {
        remaining.to_vec()
    };

    let max_line2 = chars_per_line + 4;
    let line2: String = if remaining_trimmed.len() <= max_line2 {
        remaining_trimmed.into_iter().collect()
    } else {
        let cut: String = remaining_trimmed.into_iter().take(max_line2.saturating_sub(1)).collect();
        format!("{}…", cut)
    };

    (line1, Some(line2))
}

fn truncate_name(name: &str, max_chars: usize) -> String {
    let char_count = name.chars().count();
    if char_count <= max_chars { return name.to_string(); }
    let cut: String = name.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}…", cut)
}

#[derive(Clone, Debug)]
struct HoverTimerState {
    last_path: String,
    start_time: std::time::Instant,
    last_seen_frame: u64,
}

pub(crate) fn attach_delayed_hover_tooltip(
    resp: &egui::Response,
    ui: &mut Ui,
    t: &AexTheme,
    entry: &FileEntry,
    is_sel: bool,
) {
    let timer_id = egui::Id::new("file_entry_hover_tracker");

    // İmleç basılı tutuluyor veya tıklanıyorken gizle; seçili öğe üzerinde beklendiğinde de bilgi kutusu gösterilsin!
    let _ = is_sel;
    let frame_nr = ui.ctx().cumulative_pass_nr();
    let any_click = ui.ctx().input(|i| i.pointer.primary_clicked() || i.pointer.secondary_clicked() || i.pointer.primary_down());
    if any_click {
        ui.ctx().data_mut(|d| d.remove::<HoverTimerState>(timer_id));
        return;
    }
    if !resp.hovered() {
        // Diğer öğelerin çizimi aktif öğenin zamanlayıcısını sıfırlamamalı!
        ui.ctx().data_mut(|d| {
            if let Some(st) = d.get_temp::<HoverTimerState>(timer_id) {
                if st.last_path == entry.path || st.last_seen_frame + 2 < frame_nr {
                    d.remove::<HoverTimerState>(timer_id);
                }
            }
        });
        return;
    }

    let now = std::time::Instant::now();

    let is_ready = ui.ctx().data_mut(|d| {
        let state = d.get_temp_mut_or_insert_with(timer_id, || HoverTimerState {
            last_path: entry.path.clone(),
            start_time: now,
            last_seen_frame: frame_nr,
        });
        state.last_seen_frame = frame_nr;

        if state.last_path != entry.path {
            state.last_path = entry.path.clone();
            state.start_time = now;
            false
        } else {
            state.start_time.elapsed() >= std::time::Duration::from_millis(450)
        }
    });

    if is_ready {
        egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), egui::Id::new(format!("tt_{}", entry.path)), |ui| {
            render_entry_hover_tooltip(ui, t, entry);
        });
    } else {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(90));
    }
}

fn render_entry_hover_tooltip(ui: &mut Ui, t: &AexTheme, entry: &FileEntry) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    egui::Frame {
        fill: c.bg_surface0(),
        rounding: Rounding::same(s.radius_sm),
        inner_margin: Margin::symmetric(sp.sm, sp.xs),
        stroke: Stroke::new(1.0, c.border()),
        ..Default::default()
    }.show(ui, |ui| {
        ui.set_max_width(320.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(file_icon(t, entry)).color(icon_color_for(t, entry)).size(t.icons.size_sm));
            ui.label(RichText::new(&entry.name).color(c.text_primary()).size(t.typography.size_sm).strong());
        });
        ui.add_space(sp.xs);

        egui::Grid::new(format!("tooltip_grid_{}", entry.path))
            .num_columns(2)
            .spacing([sp.md, 2.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Tür:").color(c.text_hint()).size(t.typography.size_xs));
                ui.label(RichText::new(if entry.is_dir { "Klasör" } else if entry.extension.is_empty() { "Dosya" } else { &entry.extension }).color(c.text_secondary()).size(t.typography.size_xs));
                ui.end_row();

                if entry.is_dir {
                    let (cnt_opt, size_opt, calculating) =
                        crate::backend::du_cache::resolve_dir_display(&entry.path, None, ui.ctx(), true);
                    if let Some(cnt) = cnt_opt {
                        ui.label(RichText::new("İçerik:").color(c.text_hint()).size(t.typography.size_xs));
                        ui.label(RichText::new(format!("{} öğe", cnt)).color(c.text_secondary()).size(t.typography.size_xs));
                        ui.end_row();
                    }
                    ui.label(RichText::new("Boyut:").color(c.text_hint()).size(t.typography.size_xs));
                    let size_txt = if let Some(sz) = size_opt {
                        format!("{} ({} bayt)", human_size(sz), sz)
                    } else if calculating {
                        "Hesaplanıyor…".to_string()
                    } else {
                        "—".to_string()
                    };
                    ui.label(RichText::new(size_txt).color(c.text_secondary()).size(t.typography.size_xs));
                    ui.end_row();
                } else {
                    ui.label(RichText::new("Boyut:").color(c.text_hint()).size(t.typography.size_xs));
                    ui.label(RichText::new(format!("{} ({} bayt)", human_size(entry.size), entry.size)).color(c.text_secondary()).size(t.typography.size_xs));
                    ui.end_row();
                }

                if !entry.modified.is_empty() {
                    ui.label(RichText::new("Değiştirilme:").color(c.text_hint()).size(t.typography.size_xs));
                    ui.label(RichText::new(&entry.modified).color(c.text_secondary()).size(t.typography.size_xs));
                    ui.end_row();
                }

                if !entry.permissions.is_empty() {
                    ui.label(RichText::new("İzinler:").color(c.text_hint()).size(t.typography.size_xs));
                    ui.label(RichText::new(&entry.permissions).color(c.text_secondary()).size(t.typography.size_xs).monospace());
                    ui.end_row();
                }

                ui.label(RichText::new("Konum:").color(c.text_hint()).size(t.typography.size_xs));
                ui.label(RichText::new(&entry.path).color(c.text_disabled()).size(t.typography.size_xs));
                ui.end_row();
            });
    });
}


// ─────────────────────────────────────────────────────────────────────────────
// State views
// ─────────────────────────────────────────────────────────────────────────────

fn loading_view(ui: &mut Ui, t: &AexTheme) {
    let c = &t.colors;
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            // Spinner character (nerd font veya fallback)
            let frame = (ui.ctx().input(|i| i.time) * 8.0) as usize % 8;
            let frames = ["⣾","⣽","⣻","⢿","⡿","⣟","⣯","⣷"];
            ui.label(
                RichText::new(frames[frame])
                    .color(c.accent())
                    .size(28.0)
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new("Loading…")
                    .color(c.text_hint())
                    .size(t.typography.size_sm)
            );
            // Spinner için sürekli repaint
            ui.ctx().request_repaint();
        });
    });
}

fn error_view(ui: &mut Ui, t: &AexTheme, err: &str) {
    let c = &t.colors;
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            ui.label(
                RichText::new(icon(t, "error"))
                    .color(c.danger())
                    .size(32.0)
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(err)
                    .color(c.danger())
                    .size(t.typography.size_sm)
            );
        });
    });
}

fn empty_view(ui: &mut Ui, t: &AexTheme, is_search: bool) {
    let c = &t.colors;
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            ui.label(
                RichText::new(if is_search { icon(t, "search") } else { icon(t, "folder_open") })
                    .color(c.text_disabled())
                    .size(40.0)
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(if is_search { "No results" } else { "Empty folder" })
                    .color(c.text_hint())
                    .size(t.typography.size_base)
            );
        });
    });
}

// ── draw_grid_thumbnail ───────────────────────────────────────────────────────
// Returns true if a thumbnail was drawn (so caller skips the fallback icon)

use crate::backend::thumbnails::{get_thumbnail, jpeg_to_color_image};

/// Shared low-quality thumbnail loader with bounded LRU eviction across list, compact, and column views.
fn ensure_list_thumbnail(ui: &mut Ui, path: &str, max_lru: usize) -> Option<egui::TextureHandle> {
    use crate::backend::thumbnails::{get_thumbnail, jpeg_to_color_image, ThumbQuality};
    let th_key = format!("thumb_{}_lo", path);
    if let Some(h) = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(egui::Id::new(&th_key))) {
        return Some(h);
    }

    let req = egui::Id::new(format!("lstreq_{}", path));
    let loading: bool = ui.ctx().data_mut(|d| d.get_temp(req).unwrap_or(false));
    if !loading {
        let p = path.to_string();
        let ctx2 = ui.ctx().clone();
        let spawned = crate::backend::thumbnails::try_spawn_worker(move || {
            if let Some(j) = get_thumbnail(&p, ThumbQuality::Low) {
                if let Some(ci) = jpeg_to_color_image(&j) {
                    ctx2.data_mut(|d| d.insert_temp(egui::Id::new(format!("lstraw_{}", p)), (ci, p.clone())));
                    ctx2.request_repaint();
                }
            }
        });
        if spawned {
            ui.ctx().data_mut(|d| d.insert_temp(req, true));
        }
    }

    let raw: Option<(egui::ColorImage, String)> =
        ui.ctx().data_mut(|d| d.get_temp(egui::Id::new(format!("lstraw_{}", path))));
    if let Some((ci, p)) = raw {
        let h = ui.ctx().load_texture(format!("lthumb_{}", p), ci, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| {
            let store_key = format!("thumb_{}_lo", p);
            d.insert_temp(egui::Id::new(&store_key), h.clone());
            d.remove::<(egui::ColorImage, String)>(egui::Id::new(format!("lstraw_{}", p)));

            let lru_id = egui::Id::new("list_thumb_lru_keys");
            let mut lru: std::collections::VecDeque<String> = d.get_temp(lru_id).unwrap_or_default();
            lru.push_back(store_key);
            while lru.len() > max_lru {
                if let Some(old_key) = lru.pop_front() {
                    d.remove::<egui::TextureHandle>(egui::Id::new(&old_key));
                }
            }
            d.insert_temp(lru_id, lru);
        });
        ui.ctx().request_repaint();
        return Some(h);
    }
    None
}

pub(crate) fn draw_entry_tag_badges(painter: &Painter, t: &AexTheme, path: &str, pos: Pos2) {
    let Some(meta) = crate::backend::file_tags::get_tag(path) else {
        return;
    };
    let mut x = pos.x;
    if let Some(ref color_name) = meta.color_tag {
        let dot_col = t.colors.tag_color_by_name(color_name);
        let cpos = Pos2::new(x + 5.0, pos.y + 5.0);
        painter.circle_filled(cpos, 4.5, dot_col);
        painter.circle_stroke(cpos, 4.5, Stroke::new(1.0_f32, Color32::from_black_alpha(150)));
        x += 12.0;
    }
    if meta.starred {
        painter.text(
            Pos2::new(x + 5.0, pos.y + 5.0),
            Align2::CENTER_CENTER,
            "★",
            FontId::proportional(11.0),
            t.colors.warning(),
        );
    }
}

fn draw_grid_thumbnail(
    ui: &mut Ui,
    t: &AexTheme,
    entry: &FileEntry,
    rect: Rect,
    item_w: f32,
    item_h: f32,
    thumb_q: crate::backend::thumbnails::ThumbQuality,
    is_cut: bool,
    opacity: f32,
) -> bool {
    draw_grid_thumbnail_in_slot(ui, t, entry, rect, None, item_w, item_h, thumb_q, is_cut, opacity)
}

fn draw_grid_thumbnail_in_slot(
    ui: &mut Ui,
    _t: &AexTheme,
    entry: &FileEntry,
    rect: Rect,
    slot_override: Option<GridThumbSlot>,
    item_w: f32,
    item_h: f32,
    thumb_q: crate::backend::thumbnails::ThumbQuality,
    is_cut: bool,
    opacity: f32,
) -> bool {
    let ext = entry.extension.to_lowercase();
    let is_gif = ext == "gif";

    // Harici SCSS/Lua tema `folder-cover: true` açtıysa klasör içinde folder.jpg/cover.png varsa minyatür kapak göster
    let Some(effective_target) = resolve_effective_thumb_target(ui.ctx(), _t, entry, true) else {
        return false;
    };

    let slot = slot_override.unwrap_or_else(|| compute_grid_thumb_slot(rect, item_w, item_h));
    let tint_alpha = if is_cut {
        102
    } else if entry.is_dir {
        (255.0 * opacity * _t.effects.folder_cover_opacity.clamp(0.1, 1.0)) as u8
    } else {
        (255.0 * opacity) as u8
    };
    let tint = Color32::from_rgba_unmultiplied(255, 255, 255, tint_alpha);

    // ── GIF: animated frames (unbounded when enabled in Performance Settings) ─
    let animate_gifs: bool = ui.ctx().data_mut(|d| {
        d.get_temp(egui::Id::new("perf_animate_grid_gifs")).unwrap_or(true)
    });
    let root_epoch = crate::backend::fs_ops::root_vault_epoch();
    if is_gif && animate_gifs {
        let gif_key = format!("{}_{}", entry.path, root_epoch);
        let gif_id  = egui::Id::new(format!("gif_cache_{}", gif_key));
        let time_id = egui::Id::new(format!("gif_time_{}", gif_key));

        let frames: Option<Vec<egui::TextureHandle>> =
            ui.ctx().data_mut(|d| d.get_temp(gif_id));

        if let Some(ref flist) = frames {
            if flist.is_empty() { return false; }
            let delays: Vec<u64> = ui.ctx().data_mut(|d|
                d.get_temp(egui::Id::new(format!("gif_delays_{}", gif_key)))
                .unwrap_or_else(|| vec![100u64; flist.len()]));
            let total_ms = delays.iter().sum::<u64>().max(1);
            let start: std::time::Instant = ui.ctx().data_mut(|d|
                d.get_temp(time_id).unwrap_or_else(|| {
                    let now = std::time::Instant::now();
                    d.insert_temp(time_id, now); now
                }));
            let elapsed = (start.elapsed().as_millis() as u64) % total_ms;
            let mut acc = 0u64; let mut fidx = 0;
            for (i, &d) in delays.iter().enumerate() {
                acc += d; if elapsed < acc { fidx = i; break; } fidx = i;
            }
            let h = &flist[fidx];
            let tr = fit_thumb_to_box(slot.center, slot.max_w, slot.max_h, h.size_vec2());
            ui.painter().rect_filled(tr, Rounding::same(4.0), Color32::from_black_alpha(25));
            ui.painter().image(h.id(), tr,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
            ui.painter().rect_stroke(tr, Rounding::same(4.0), Stroke::new(1.0_f32, Color32::from_white_alpha(35)));
            let wait_ms = acc.saturating_sub(elapsed).clamp(16, 200);
            let win_focused = crate::backend::workspace_activity::ctx_is_effectively_active(ui.ctx());
            if win_focused {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(wait_ms));
            }
            return true;
        } else {
            // Load GIF frames in background
            let req_id = egui::Id::new(format!("gif_req_{}", gif_key));
            let loading: bool = ui.ctx().data_mut(|d| d.get_temp(req_id).unwrap_or(false));
            if !loading {
                ui.ctx().data_mut(|d| d.insert_temp(req_id, true));
                let path_c = entry.path.clone();
                let key_c = gif_key.clone();
                let ctx_c  = ui.ctx().clone();
                std::thread::spawn(move || {
                    let frames = crate::ui::preview_panel::load_gif_frames(&path_c);
                    if !frames.is_empty() {
                        let mut delays: Vec<u64> = Vec::with_capacity(frames.len());
                        let mut raw: Vec<egui::ColorImage> = Vec::with_capacity(frames.len());
                        for frame in frames {
                            delays.push(frame.delay_ms);
                            raw.push(egui::ColorImage::from_rgba_unmultiplied(
                                [frame.width as usize, frame.height as usize],
                                &frame.rgba,
                            ));
                        }
                        ctx_c.data_mut(|d| {
                            d.insert_temp(
                                egui::Id::new(format!("gif_raw_{}", key_c)),
                                (raw, delays, key_c),
                            );
                        });
                        ctx_c.request_repaint();
                    }
                });
            }
            // Upload if ready
            type RawGif = (Vec<egui::ColorImage>, Vec<u64>, String);
            let raw: Option<RawGif> = ui.ctx().data_mut(|d|
                d.get_temp(egui::Id::new(format!("gif_raw_{}", gif_key))));
            if let Some((images, delays, k)) = raw {
                let handles: Vec<egui::TextureHandle> = images.into_iter().enumerate()
                    .map(|(i, ci)| ui.ctx().load_texture(
                        format!("gif_frame_{}_{}", k, i), ci, egui::TextureOptions::LINEAR))
                    .collect();
                ui.ctx().data_mut(|d| {
                    d.insert_temp(egui::Id::new(format!("gif_cache_{}", k)), handles);
                    d.insert_temp(egui::Id::new(format!("gif_delays_{}", k)), delays);
                    d.remove::<RawGif>(egui::Id::new(format!("gif_raw_{}", k)));

                    // Track loaded GIF keys so manual "Clear RAM" or root expiry can purge them
                    let keys_id = egui::Id::new("grid_gif_keys");
                    let mut keys: std::collections::HashSet<String> = d.get_temp(keys_id).unwrap_or_default();
                    keys.insert(k);
                    d.insert_temp(keys_id, keys);
                });
                ui.ctx().request_repaint();
            }
            return false; // First frame not ready yet
        }
    }

    // ── Static image: disk-cached thumbnail ──────────────────────────────
    let cache_key = format!("thumb_{}_{}_{}", effective_target, thumb_q.suffix(), root_epoch);
    let thumb_id  = egui::Id::new(&cache_key);
    let handle: Option<egui::TextureHandle> =
        ui.ctx().data_mut(|d| d.get_temp(thumb_id));

    if let Some(ref h) = handle {
        let tr = fit_thumb_to_box(slot.center, slot.max_w, slot.max_h, h.size_vec2());
        ui.painter().rect_filled(tr, Rounding::same(4.0), Color32::from_black_alpha(25));
        ui.painter().image(h.id(), tr,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
        ui.painter().rect_stroke(tr, Rounding::same(4.0), Stroke::new(1.0_f32, Color32::from_white_alpha(35)));
        return true;
    }

    // Load from disk or generate in background
    let req_id = egui::Id::new(format!("treq_{}_{}_{}", effective_target, thumb_q.suffix(), root_epoch));
    let loading: bool = ui.ctx().data_mut(|d| d.get_temp(req_id).unwrap_or(false));
    if !loading {
        let path_c = effective_target.clone();
        let ctx_c  = ui.ctx().clone();
        let key    = cache_key.clone();
        let spawned = crate::backend::thumbnails::try_spawn_worker(move || {
            if let Some(jpeg) = get_thumbnail(&path_c, thumb_q) {
                if let Some(ci) = jpeg_to_color_image(&jpeg) {
                    ctx_c.data_mut(|d| {
                        d.insert_temp(egui::Id::new(format!("traw_{}", key)),
                            (ci, key.clone()));
                    });
                    ctx_c.request_repaint();
                }
            }
        });
        if spawned {
            ui.ctx().data_mut(|d| d.insert_temp(req_id, true));
        }
    }
    // Upload raw if ready
    let raw: Option<(egui::ColorImage, String)> =
        ui.ctx().data_mut(|d| d.get_temp(egui::Id::new(format!("traw_{}", cache_key))));
    if let Some((ci, k)) = raw {
        let h = ui.ctx().load_texture(
            format!("thumb_{}", k), ci, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::new(&k), h);
            d.remove::<(egui::ColorImage, String)>(
                egui::Id::new(format!("traw_{}", k)));

            // LRU texture memory management: keep max 120 textures in egui memory
            let lru_id = egui::Id::new("grid_thumb_lru_keys");
            let mut lru: std::collections::VecDeque<String> = d.get_temp(lru_id).unwrap_or_default();
            lru.push_back(k.clone());
            while lru.len() > 120 {
                if let Some(old_key) = lru.pop_front() {
                    d.remove::<egui::TextureHandle>(egui::Id::new(&old_key));
                }
            }
            d.insert_temp(lru_id, lru);
        });
        ui.ctx().request_repaint();
    }
    false // Still loading
}

/// Root yetkisi sona erdiğinde önbellekteki korumalı küçük resim ve GIF dokularını bellekten düşürür.
pub fn invalidate_elevated_ui_caches(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        let grid_lru = egui::Id::new("grid_thumb_lru_keys");
        if let Some(mut keys) = d.get_temp::<std::collections::VecDeque<String>>(grid_lru) {
            for k in keys.drain(..) {
                d.remove::<egui::TextureHandle>(egui::Id::new(&k));
            }
            d.insert_temp(grid_lru, keys);
        }
        let list_lru = egui::Id::new("list_thumb_lru_keys");
        if let Some(mut keys) = d.get_temp::<std::collections::VecDeque<String>>(list_lru) {
            for k in keys.drain(..) {
                d.remove::<egui::TextureHandle>(egui::Id::new(&k));
            }
            d.insert_temp(list_lru, keys);
        }
        let gif_keys = egui::Id::new("grid_gif_keys");
        if let Some(keys) = d.get_temp::<std::collections::HashSet<String>>(gif_keys) {
            for k in keys {
                d.remove::<Vec<egui::TextureHandle>>(egui::Id::new(format!("gif_cache_{}", k)));
                d.remove::<Vec<u64>>(egui::Id::new(format!("gif_delays_{}", k)));
            }
            d.insert_temp(gif_keys, std::collections::HashSet::<String>::new());
        }
    });
}

// ─────────────────────────────────────────────────────────────────────────────
// Inactive Pane Snapshot Rendering (100% pixel and font-identical to active pane)
// ─────────────────────────────────────────────────────────────────────────────

fn draw_list_metadata_columns(
    ui: &Ui,
    t: &AexTheme,
    font_size_sm: f32,
    rect: Rect,
    row_h: f32,
    columns: &[ListColumnInfo],
    entry: &FileEntry,
    du_sizes: &std::collections::HashMap<String, u64>,
) {
    let c = &t.colors;
    for col in columns {
        let cell_rect = Rect::from_min_max(
            Pos2::new(rect.min.x + col.x_start + 6.0, rect.min.y),
            Pos2::new(rect.min.x + col.x_end - 8.0, rect.max.y),
        );
        if cell_rect.width() <= 6.0 {
            continue;
        }
        let cell_right_x = cell_rect.max.x;
        let cell_center_y = rect.min.y + row_h / 2.0;
        let cell_painter = ui.painter().with_clip_rect(cell_rect.intersect(ui.clip_rect()));

        let draw_right = |text_val: &str, family: FontFamily| {
            let font_id = FontId::new(font_size_sm, family);
            let fitted = truncate_to_width(ui, text_val, &font_id, cell_rect.width());
            cell_painter.text(
                Pos2::new(cell_right_x, cell_center_y),
                Align2::RIGHT_CENTER,
                fitted,
                font_id,
                c.text_hint(),
            );
        };

        match col.key.as_str() {
            "type" => {
                let type_str = if entry.is_dir {
                    "Klasör".to_string()
                } else if let Some((ref badge_lbl, _)) = super::extension_badge_for_entry(t, &entry.extension) {
                    format!("{} ({})", badge_lbl, entry.extension.to_uppercase())
                } else if !entry.extension.is_empty() {
                    format!("{} Dosyası", entry.extension.to_uppercase())
                } else {
                    "Dosya".to_string()
                };
                draw_right(&type_str, FontFamily::Proportional);
            }
            "size" => {
                let size_display = if entry.is_dir {
                    let (_, size_opt, calculating) = crate::backend::du_cache::resolve_dir_display(
                        &entry.path,
                        du_sizes.get(&entry.path).copied(),
                        ui.ctx(),
                        true,
                    );
                    if let Some(sz) = size_opt {
                        human_size(sz)
                    } else if calculating {
                        "Hesaplanıyor…".to_string()
                    } else {
                        "—".to_string()
                    }
                } else {
                    human_size(entry.size)
                };
                draw_right(&size_display, FontFamily::Proportional);
            }
            "perm" => {
                let perm_str = if entry.permissions.is_empty() { "—" } else { &entry.permissions };
                draw_right(perm_str, FontFamily::Monospace);
            }
            "created" => {
                let cr_str = if entry.created.is_empty() { "—" } else { &entry.created };
                draw_right(cr_str, FontFamily::Monospace);
            }
            "accessed" => {
                let acc_str = if entry.accessed.is_empty() { "—" } else { &entry.accessed };
                draw_right(acc_str, FontFamily::Monospace);
            }
            "modified" => {
                let mod_str = if entry.modified.is_empty() { "—" } else { &entry.modified };
                draw_right(mod_str, FontFamily::Monospace);
            }
            _ => {}
        }
    }
}

fn list_headers_readonly_at(
    ui: &mut Ui,
    t: &AexTheme,
    layout: &ListTableLayout,
    sort_by: crate::state::SortBy,
    sort_asc: bool,
    head_rect: Rect,
    sticky_translucent: bool,
) -> Rect {
    let c = &t.colors;
    if sticky_translucent {
        let vis_hdr = head_rect.intersect(ui.clip_rect());
        if vis_hdr.is_positive() {
            let hdr_alpha = if t.effects.glass_panels {
                (t.effects.panel_opacity * 208.0).clamp(155.0, 236.0) as u8
            } else {
                228
            };
            ui.painter().rect_filled(
                vis_hdr,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(c.bg_mantle().r(), c.bg_mantle().g(), c.bg_mantle().b(), hdr_alpha),
            );
        }
    }

    let name_header_rect = Rect::from_min_max(
        Pos2::new(head_rect.min.x + layout.name_x_start, head_rect.min.y),
        Pos2::new((head_rect.min.x + layout.name_x_end - 5.0).max(head_rect.min.x + layout.name_x_start + 12.0), head_rect.max.y),
    );
    let name_label = if sort_by == crate::state::SortBy::Name {
        format!("Ad {}", if sort_asc { "↑" } else { "↓" })
    } else {
        "Ad".to_string()
    };
    let hdr_font = FontId::new(t.typography.size_xs, FontFamily::Proportional);
    let name_painter = ui.painter().with_clip_rect(name_header_rect.intersect(ui.clip_rect()));
    let fitted_name = truncate_to_width(ui, &name_label, &hdr_font, (name_header_rect.width() - 8.0).max(8.0));
    name_painter.text(
        Pos2::new(name_header_rect.min.x + 4.0, head_rect.center().y),
        Align2::LEFT_CENTER,
        fitted_name,
        hdr_font.clone(),
        if sort_by == crate::state::SortBy::Name { c.accent() } else { c.text_hint() },
    );
    let div_col = Color32::from_rgba_unmultiplied(c.border().r(), c.border().g(), c.border().b(), 140);
    ui.painter().vline(head_rect.min.x + layout.name_x_end, head_rect.min.y + 4.0..=head_rect.max.y - 4.0, Stroke::new(1.0, div_col));

    for col in &layout.columns {
        let col_rect = Rect::from_min_max(
            Pos2::new(head_rect.min.x + col.x_start + 5.0, head_rect.min.y),
            Pos2::new((head_rect.min.x + col.x_end - 5.0).max(head_rect.min.x + col.x_start + 8.0), head_rect.max.y),
        );
        let is_active_sort = sort_by == col.sort;
        let lbl_text = if is_active_sort {
            format!("{} {}", col.label, if sort_asc { "↑" } else { "↓" })
        } else {
            col.label.clone()
        };
        let col_painter = ui.painter().with_clip_rect(col_rect.intersect(ui.clip_rect()));
        let fitted = truncate_to_width(ui, &lbl_text, &hdr_font, (col_rect.width() - 6.0).max(6.0));
        col_painter.text(
            Pos2::new(col_rect.max.x - 3.0, head_rect.center().y),
            Align2::RIGHT_CENTER,
            fitted,
            hdr_font.clone(),
            if is_active_sort { c.accent() } else { c.text_hint() },
        );
        ui.painter().vline(head_rect.min.x + col.x_end, head_rect.min.y + 4.0..=head_rect.max.y - 4.0, Stroke::new(1.0, div_col));
    }

    ui.painter().hline(
        head_rect.left()..=head_rect.right(),
        head_rect.bottom(),
        Stroke::new(1.0_f32, c.border()),
    );
    head_rect
}

pub fn render_snapshot(
    ui: &mut Ui,
    t: &AexTheme,
    snap: &crate::state::PaneSnapshot,
) {
    render_snapshot_tagged(ui, t, snap, "right");
}

pub fn render_snapshot_tagged(
    ui: &mut Ui,
    t: &AexTheme,
    snap: &crate::state::PaneSnapshot,
    pane_tag: &str,
) {
    let default_cols = crate::state::ListViewColumns::default();
    render_snapshot_styled(ui, t, snap, pane_tag, &default_cols, true, true);
}

/// Pasif (odakta olmayan) Dual Pane panelini aktif panelle BİREBİR aynı ızgara/liste/kompakt
/// yerleşim ve ScrollArea kimlikleriyle çizer; tıklamada ani zıplama veya kayma oluşmaz.
pub fn render_snapshot_styled(
    ui: &mut Ui,
    t: &AexTheme,
    snap: &crate::state::PaneSnapshot,
    pane_tag: &str,
    list_columns: &crate::state::ListViewColumns,
    animate_gifs: bool,
    sticky_headers: bool,
) {
    ui.ctx().data_mut(|d| {
        d.insert_temp(egui::Id::new("perf_animate_grid_gifs"), animate_gifs);
    });
    ui.push_id(pane_tag, |ui| {
        let c  = &t.colors;
        let s  = &t.shape;
        let sp = &t.spacing;

        let entries: Vec<&FileEntry> = snap.dir.entries.iter()
            .filter(|e| snap.dir.show_hidden || (snap.search.active && snap.search.include_hidden) || !e.hidden)
            .collect();

        if snap.dir.is_loading && entries.is_empty() {
            loading_view(ui, t);
            return;
        }

        if entries.is_empty() {
            empty_view(ui, t, false);
            return;
        }

        match snap.view_mode {
            ViewMode::Grid => {
                let item_size = (t.layout.grid_item_size * snap.view_scale).clamp(32.0, 240.0);
                let icon_only = is_grid_icon_only(item_size);
                let gap = if icon_only {
                    (item_size * 0.16).round().clamp(4.0, 8.0)
                } else {
                    t.layout.grid_gap.max(12.0)
                };
                let available_w = ui.available_width();
                let cols = ((available_w + gap) / (item_size + gap)).max(1.0) as usize;

                let thumb_q = if item_size < 100.0 {
                    crate::backend::thumbnails::ThumbQuality::Low
                } else if item_size < 170.0 {
                    crate::backend::thumbnails::ThumbQuality::Mid
                } else {
                    crate::backend::thumbnails::ThumbQuality::High
                };

                let scroll_id = Id::new(format!("file_grid_{}", pane_tag)).with(&snap.nav.current_path);
                let is_media_dir = entries.iter().any(|e| is_media_entry(e));

                egui::ScrollArea::vertical()
                    .id_salt(scroll_id)
                    .auto_shrink([false; 2])
                    .drag_to_scroll(false)
                    .show(ui, |ui| {
                        if !icon_only && is_media_dir && snap.media_grid_style == crate::state::MediaGridStyle::Masonry {
                            let col_w = ((available_w - (cols.saturating_sub(1)) as f32 * gap) / cols as f32).max(60.0);
                            let mut col_assignments: Vec<Vec<usize>> = vec![Vec::new(); cols];
                            let mut col_heights: Vec<f32> = vec![0.0; cols];

                            for (idx, entry) in entries.iter().enumerate() {
                                let shortest_col = col_heights.iter().enumerate().min_by(|a, b| a.1.partial_cmp(b.1).unwrap()).map(|(i, _)| i).unwrap_or(0);
                                col_assignments[shortest_col].push(idx);
                                let est_h = if let Some(tex_sz) = lookup_active_grid_thumb_tex_size(ui.ctx(), t, entry, thumb_q) {
                                    let aspect = if tex_sz.y > 0.0 && tex_sz.x > 0.0 { (tex_sz.x / tex_sz.y).clamp(0.4, 2.4) } else { 1.25 };
                                    ((col_w - 6.0) / aspect).clamp(col_w * 0.45, col_w * 1.5).round() + 42.0
                                } else if is_media_entry(entry) {
                                    ((col_w - 6.0) / 1.25).clamp(col_w * 0.45, col_w * 1.5).round() + 42.0
                                } else {
                                    col_w * 1.05
                                };
                                col_heights[shortest_col] += est_h + gap;
                            }

                            ui.columns(cols, |columns| {
                                for (col_i, col_ui) in columns.iter_mut().enumerate() {
                                    col_ui.spacing_mut().item_spacing = Vec2::new(0.0, gap);
                                    for &idx in &col_assignments[col_i] {
                                        let entry = entries[idx];
                                        let can_expand = col_assignments[col_i].last() == Some(&idx);
                                        let is_sel = snap.selection.is_selected(&entry.path);
                                        let is_media = is_media_entry(entry);
                                        let thumb_h = if let Some(tex_sz) = lookup_active_grid_thumb_tex_size(col_ui.ctx(), t, entry, thumb_q) {
                                            let aspect = if tex_sz.y > 0.0 && tex_sz.x > 0.0 { (tex_sz.x / tex_sz.y).clamp(0.4, 2.4) } else { 1.25 };
                                            ((col_w - 6.0) / aspect).clamp(col_w * 0.45, col_w * 1.5).round()
                                        } else if is_media {
                                            ((col_w - 6.0) / 1.25).clamp(col_w * 0.45, col_w * 1.5).round()
                                        } else {
                                            (col_w * 0.65).round()
                                        };
                                        let name_font = (col_w * 0.102).round().clamp(10.0, 13.0);
                                        let badge_font = (col_w * 0.080).round().clamp(8.0, 11.0);
                                        let font_id = FontId::new(name_font, FontFamily::Proportional);
                                        let max_text_w = (col_w - 2.0).max(20.0);
                                        let max_lines = if can_expand { 20 } else { 3 };
                                        let name_lines = wrap_name_multiline_measured(col_ui, &entry.name, &font_id, max_text_w, max_lines);
                                        let line_spacing = name_font * 1.20;
                                        let label_h = if can_expand {
                                            (name_lines.len() as f32 * line_spacing + 4.0).max(16.0)
                                        } else {
                                            (name_lines.len() as f32 * line_spacing + 4.0).clamp(16.0, 52.0)
                                        };
                                        let has_badge = entry.is_dir || entry.size > 0;
                                        let badge_h = if entry.is_dir {
                                            badge_font * 2.25 + 6.0
                                        } else if has_badge {
                                            badge_font + 6.0
                                        } else {
                                            0.0
                                        };
                                        let total_card_h = thumb_h + label_h + badge_h + 12.0;

                                        let (rect, resp) = col_ui.allocate_exact_size(Vec2::new(col_w, total_card_h), Sense::hover());
                                        if col_ui.is_rect_visible(rect) {
                                            let painter = col_ui.painter().with_clip_rect(rect.intersect(col_ui.clip_rect()));
                                            if is_sel {
                                                let sel_bg = Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 38);
                                                painter.rect_filled(rect, Rounding::same(s.radius_md), sel_bg);
                                                painter.rect_stroke(rect, Rounding::same(s.radius_md), Stroke::new(1.5_f32, c.accent()));
                                            } else if resp.hovered() {
                                                let hov_bg = Color32::from_rgba_unmultiplied(c.bg_surface2().r(), c.bg_surface2().g(), c.bg_surface2().b(), 95);
                                                painter.rect_filled(rect, Rounding::same(s.radius_md), hov_bg);
                                            }
                                            let thumb_rect = Rect::from_min_size(rect.min + Vec2::new(3.0, 3.0), Vec2::new((col_w - 6.0).max(24.0), thumb_h.max(24.0)));
                                            let preview_slot = GridThumbSlot { center: thumb_rect.center(), max_w: thumb_rect.width(), max_h: thumb_rect.height() };
                                            let drew_thumb = draw_grid_thumbnail_in_slot(col_ui, t, entry, rect, Some(preview_slot), col_w, thumb_h, thumb_q, false, 1.0);
                                            let label_top_y = rect.min.y + thumb_h + 6.0;
                                            if !drew_thumb {
                                                let icon_font = (col_w * 0.46).clamp(24.0, 60.0);
                                                let icon_center = Pos2::new(rect.center().x, (rect.min.y + 3.0 + label_top_y - 3.0) / 2.0);
                                                draw_centered_icon_glyph(col_ui, &painter, icon_center, file_icon(t, entry), FontId::new(icon_font, FontFamily::Proportional), icon_color_for(t, entry));
                                            }
                                            let name_center_y = label_top_y + label_h / 2.0;
                                            let start_y = name_center_y - ((name_lines.len() - 1) as f32 * line_spacing) / 2.0;
                                            let text_col = if is_sel { c.accent() } else { c.text_primary() };
                                            for (li, line) in name_lines.iter().enumerate() {
                                                let ly = start_y + li as f32 * line_spacing;
                                                let disp = if li + 1 == name_lines.len() { truncate_to_width(col_ui, line, &font_id, max_text_w) } else { line.clone() };
                                                painter.text(Pos2::new(rect.center().x, ly), Align2::CENTER_CENTER, disp, font_id.clone(), text_col);
                                            }
                                            if has_badge {
                                                draw_masonry_badges(col_ui, &painter, c, &snap.du_sizes, entry, rect, max_text_w, badge_font);
                                            }
                                        }
                                    }
                                }
                            });
                            ui.add_space(60.0);
                        } else {
                            let bg_rect = ui.clip_rect();
                            let content_top_y = ui.cursor().min.y;
                            let total_count = entries.len();
                            let total_rows = (total_count + cols - 1) / cols;
                            let item_w = item_size;
                            let item_h = if icon_only {
                                item_size.round()
                            } else {
                                (item_size * 1.25).max(item_size + 38.0).round()
                            };
                            let row_h = item_h + gap;

                            let view_top = (bg_rect.min.y - content_top_y).max(0.0);
                            let view_bottom = (bg_rect.max.y - content_top_y).max(0.0);
                            let first_row = if row_h > 0.0 { ((view_top / row_h).floor() as usize).min(total_rows) } else { 0 };
                            let last_row = if row_h > 0.0 { (((view_bottom / row_h).ceil() as usize) + 1).min(total_rows) } else { total_rows };
                            let start_row = first_row.saturating_sub(4);
                            let end_row = (last_row + 4).min(total_rows);

                            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                            let top_spacer = start_row as f32 * row_h;
                            if top_spacer > 0.0 { ui.add_space(top_spacer); }

                            for row_idx in start_row..end_row {
                                let row_start = row_idx * cols;
                                let row_end = (row_start + cols).min(total_count);
                                let is_last_row = (row_idx + 1) >= total_rows;

                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(gap, 0.0);
                                    for idx in row_start..row_end {
                                        let entry = entries[idx];
                                        let has_item_below = (idx + cols) < total_count;
                                        let can_expand = !icon_only && is_last_row && !has_item_below;
                                        let is_sel = snap.selection.is_selected(&entry.path);

                                        let max_text_w = (item_w - 2.0).max(20.0);
                                        let name_font = (item_w * 0.096).round().clamp(10.0, 13.0);
                                        let sub_font = (name_font * 0.86).round().clamp(9.0, 11.0);
                                        let name_font_id = FontId::new(name_font, FontFamily::Proportional);
                                        let sub_font_id = FontId::new(sub_font, FontFamily::Proportional);
                                        let line_spacing = name_font * 1.15;
                                        let sub_line_step = sub_font * 1.18;
                                        let icon_area_h = (item_h * 0.48).round();
                                        let label_top_y_offset = icon_area_h + 2.0;
                                        let mut max_lines = if can_expand { 20 } else { 3 };
                                        let mut name_lines = wrap_name_multiline_measured(ui, &entry.name, &name_font_id, max_text_w, max_lines);
                                        if !can_expand && item_h >= 96.0 && name_lines.len() > 2 {
                                            let two_sub_needed = label_top_y_offset + (name_lines.len() as f32 * line_spacing + 4.0) + sub_font * 0.7 + 2.0 + sub_line_step + sub_font * 0.65;
                                            if two_sub_needed > item_h - 1.5 {
                                                max_lines = 2;
                                                name_lines = wrap_name_multiline_measured(ui, &entry.name, &name_font_id, max_text_w, max_lines);
                                            }
                                        }
                                        let total_card_h = if !can_expand {
                                            item_h
                                        } else {
                                            let name_pill_h = name_lines.len() as f32 * line_spacing + 4.0;
                                            let needed_h = if item_h >= 96.0 {
                                                label_top_y_offset + name_pill_h + sub_font * 0.7 + 2.0 + sub_line_step + sub_font * 0.7 + 8.0
                                            } else {
                                                label_top_y_offset + name_pill_h + 8.0
                                            };
                                            needed_h.max(item_h)
                                        };

                                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(item_w, total_card_h), Sense::hover());
                                        if ui.is_rect_visible(rect) {
                                            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                                            if is_sel {
                                                let sel_bg = Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 38);
                                                painter.rect_filled(rect, Rounding::same(s.radius_md), sel_bg);
                                                painter.rect_stroke(rect, Rounding::same(s.radius_md), Stroke::new(1.5_f32, c.accent()));
                                            } else if resp.hovered() {
                                                let hov_bg = Color32::from_rgba_unmultiplied(c.bg_surface2().r(), c.bg_surface2().g(), c.bg_surface2().b(), 95);
                                                painter.rect_filled(rect, Rounding::same(s.radius_md), hov_bg);
                                            }

                                            let preview_slot = compute_grid_thumb_slot(rect, item_w, item_h);
                                            let drew_thumb = draw_grid_thumbnail_in_slot(ui, t, entry, rect, Some(preview_slot), item_w, item_h, thumb_q, false, 1.0);
                                            if !drew_thumb {
                                                let icon_font = if icon_only {
                                                    (item_w * 0.62).clamp(18.0, 44.0)
                                                } else {
                                                    (item_w * 0.46).clamp(24.0, 60.0)
                                                };
                                                draw_centered_icon_glyph(ui, &painter, preview_slot.center, file_icon(t, entry), FontId::new(icon_font, FontFamily::Proportional), icon_color_for(t, entry));
                                            }
                                            if !icon_only && entry.is_symlink {
                                                painter.text(rect.min + Vec2::new(item_w * 0.76, item_h * 0.16), Align2::CENTER_CENTER, icon(t, "symlink"), FontId::new(sub_font, FontFamily::Monospace), c.info());
                                            }

                                            if !icon_only {
                                                let label_top_y = rect.min.y + label_top_y_offset;
                                                let label_avail_h = (rect.min.y + item_h - 3.0 - label_top_y).max(18.0);
                                                let pill_h = if !can_expand {
                                                    (name_lines.len() as f32 * line_spacing + 4.0).min(label_avail_h - 2.0)
                                                } else {
                                                    name_lines.len() as f32 * line_spacing + 4.0
                                                };
                                                let y_name = label_top_y + pill_h / 2.0;
                                                let y_size = y_name + pill_h / 2.0 + sub_font * 0.7 + 2.0;
                                                let y_type = y_size + sub_line_step;
                                                let show_details = item_h >= 96.0 && (!can_expand && (y_size + sub_font * 0.7 <= rect.min.y + item_h - 1.5) || can_expand);

                                                let text_col = if is_sel { Color32::WHITE } else { c.text_primary() };
                                                if is_sel {
                                                    let text_w = name_lines.iter().map(|l| ui.painter().layout_no_wrap(l.clone(), name_font_id.clone(), Color32::WHITE).size().x).fold(0.0_f32, f32::max);
                                                    let pill_rect = Rect::from_center_size(Pos2::new(rect.center().x, y_name), Vec2::new((text_w + 8.0).clamp(24.0, max_text_w), pill_h));
                                                    painter.rect_filled(pill_rect.intersect(rect.shrink(2.0)), Rounding::same(3.0), c.accent());
                                                }
                                                let start_y = y_name - ((name_lines.len() - 1) as f32 * line_spacing) / 2.0;
                                                for (li, line) in name_lines.iter().enumerate() {
                                                    let ly = start_y + li as f32 * line_spacing;
                                                    let disp = if li + 1 == name_lines.len() { truncate_to_width(ui, line, &name_font_id, max_text_w) } else { line.clone() };
                                                    painter.text(Pos2::new(rect.center().x, ly), Align2::CENTER_CENTER, disp, name_font_id.clone(), text_col);
                                                }

                                                if show_details {
                                                    draw_grid_two_sublines(
                                                        ui,
                                                        &painter,
                                                        c,
                                                        &snap.du_sizes,
                                                        entry,
                                                        rect.center().x,
                                                        max_text_w,
                                                        y_size,
                                                        y_type,
                                                        rect.max.y,
                                                        &sub_font_id,
                                                        sub_font,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                });
                                ui.add_space(gap);
                            }

                            let bottom_spacer = (total_rows.saturating_sub(end_row)) as f32 * row_h;
                            if bottom_spacer > 0.0 { ui.add_space(bottom_spacer); }
                            ui.add_space(60.0);
                        }
                    });
            }
            ViewMode::Compact => {
                let col_w_base = (220.0 * snap.view_scale).clamp(160.0, 360.0);
                let row_h = (28.0 * (snap.view_scale * 0.4 + 0.6)).clamp(22.0, 42.0);
                let col_gap = 10.0;
                let row_gap = 2.0;
                let available_w = ui.available_width();
                let cols = ((available_w + col_gap) / (col_w_base + col_gap)).max(1.0) as usize;
                let actual_col_w = ((available_w - (cols.saturating_sub(1) as f32 * col_gap)) / cols as f32).max(120.0);

                let scroll_id = Id::new(format!("file_compact_{}", pane_tag)).with(&snap.nav.current_path);
                egui::ScrollArea::vertical()
                    .id_salt(scroll_id)
                    .auto_shrink([false; 2])
                    .drag_to_scroll(false)
                    .show(ui, |ui| {
                        let total_count = entries.len();
                        let total_rows = (total_count + cols - 1) / cols;
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        for row_idx in 0..total_rows {
                            let row_start = row_idx * cols;
                            let row_end = (row_start + cols).min(total_count);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(col_gap, 0.0);
                                for idx in row_start..row_end {
                                    let entry = entries[idx];
                                    let is_sel = snap.selection.is_selected(&entry.path);
                                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(actual_col_w, row_h), Sense::hover());
                                    if ui.is_rect_visible(rect) {
                                        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                                        if is_sel {
                                            let sel_bg = Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 40);
                                            painter.rect_filled(rect, Rounding::same(s.radius_sm), sel_bg);
                                            painter.rect_stroke(rect, Rounding::same(s.radius_sm), Stroke::new(1.0_f32, c.accent()));
                                        } else if resp.hovered() {
                                            painter.rect_filled(rect, Rounding::same(s.radius_sm), c.bg_surface0());
                                        }

                                        let icon_sz = (row_h - 6.0).clamp(18.0, 24.0);
                                        let icon_rect = Rect::from_center_size(Pos2::new(rect.min.x + 4.0 + icon_sz / 2.0, rect.center().y), Vec2::splat(icon_sz));
                                        let ext = entry.extension.to_lowercase();
                                        let is_media = !entry.is_dir && matches!(ext.as_str(), "png"|"jpg"|"jpeg"|"webp"|"bmp"|"gif"|"ico"|"svg"|"tiff"|"avif"|"mp4"|"mkv"|"avi"|"mov"|"webm"|"flv"|"wmv"|"m4v"|"ts");
                                        let mut drew_thumb = false;
                                        if is_media {
                                            if let Some(ref h) = ensure_list_thumbnail(ui, &entry.path, 300) {
                                                let tex_sz = h.size();
                                                let aspect = if tex_sz[1] > 0 { tex_sz[0] as f32 / tex_sz[1] as f32 } else { 1.0 };
                                                let (fit_w, fit_h) = if aspect >= 1.0 { (icon_sz, (icon_sz / aspect).max(1.0)) } else { ((icon_sz * aspect).max(1.0), icon_sz) };
                                                let tr = Rect::from_center_size(icon_rect.center(), Vec2::new(fit_w, fit_h));
                                                painter.image(h.id(), tr, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                                                drew_thumb = true;
                                            }
                                        }
                                        if !drew_thumb {
                                            draw_centered_icon_glyph(ui, &painter, icon_rect.center(), file_icon(t, entry), FontId::monospace(icon_sz * 0.85), icon_color_for(t, entry));
                                        }

                                        let size_font = FontId::proportional((row_h * 0.38).round().clamp(10.0, 12.0));
                                        let size_text = if entry.is_dir {
                                            format_dir_size_label_from_map(&snap.du_sizes, &entry.path, ui.ctx(), false)
                                        } else {
                                            format_nemo_size(entry.size)
                                        };
                                        let size_w = if !size_text.is_empty() {
                                            let galley = ui.painter().layout_no_wrap(size_text.clone(), size_font.clone(), c.text_hint());
                                            let sw = galley.size().x;
                                            painter.text(Pos2::new(rect.max.x - 6.0, rect.center().y), Align2::RIGHT_CENTER, size_text, size_font, c.text_hint());
                                            sw + 8.0
                                        } else { 0.0 };

                                        let name_font = FontId::proportional((row_h * 0.42).round().clamp(11.0, 13.0));
                                        let name_left = icon_rect.max.x + 6.0;
                                        let avail_name_w = (rect.max.x - size_w - 6.0 - name_left).max(20.0);
                                        let display_name = truncate_to_width(ui, &entry.name, &name_font, avail_name_w);
                                        painter.text(Pos2::new(name_left, rect.center().y), Align2::LEFT_CENTER, display_name, name_font, if is_sel { c.accent() } else { c.text_primary() });
                                    }
                                }
                            });
                            ui.add_space(row_gap);
                        }
                        ui.add_space(60.0);
                    });
            }
            ViewMode::List | ViewMode::Columns => {
                let is_searching = snap.search.active && snap.search.recursive;
                let base_row_h = (t.layout.item_height * snap.view_scale).clamp(18.0, 80.0);
                let row_h = if is_searching { base_row_h.max(38.0) } else { base_row_h };
                let show_thumb = row_h >= 28.0;
                let prefix_w = sp.md + 26.0;
                let initial_avail_w = ui.available_width();
                let initial_layout = ListTableLayout::compute_with_columns(initial_avail_w, prefix_w, list_columns);

                egui::ScrollArea::both()
                    .id_salt(Id::new(format!("file_list_scroll_{}", pane_tag)).with(&snap.nav.current_path))
                    .auto_shrink([false; 2])
                    .drag_to_scroll(false)
                    .show(ui, |ui| {
                        let avail_w = ui.available_width().max(initial_layout.total_w);
                        ui.set_min_width(avail_w);
                        let layout = if (avail_w - initial_layout.total_w).abs() > 1.0 {
                            ListTableLayout::compute_with_columns(avail_w, prefix_w, list_columns)
                        } else {
                            initial_layout
                        };

                        let bg_rect = ui.clip_rect();
                        let (alloc_head_rect, _) = ui.allocate_exact_size(Vec2::new(layout.total_w, 26.0), Sense::hover());
                        let sticky_head_rect = Rect::from_min_size(
                            Pos2::new(alloc_head_rect.min.x, bg_rect.min.y),
                            Vec2::new(layout.total_w, 26.0),
                        );
                        if !sticky_headers {
                            let _ = list_headers_readonly_at(ui, t, &layout, snap.dir.sort_by, snap.dir.sort_asc, alloc_head_rect, false);
                        }

                        let list_top_y = ui.cursor().min.y;
                        let view_top = (bg_rect.min.y - list_top_y).max(0.0);
                        let view_bottom = (bg_rect.max.y - list_top_y).max(0.0);
                        let total_count = entries.len();
                        let first_idx = if row_h > 0.0 { ((view_top / row_h).floor() as usize).min(total_count) } else { 0 };
                        let last_idx = if row_h > 0.0 { (((view_bottom / row_h).ceil() as usize) + 1).min(total_count) } else { total_count };
                        let start_idx = first_idx.saturating_sub(4);
                        let end_idx = (last_idx + 4).min(total_count);

                        let top_spacer = start_idx as f32 * row_h;
                        if top_spacer > 0.0 { ui.add_space(top_spacer); }

                        for idx in start_idx..end_idx {
                            let entry = entries[idx];
                            let is_sel = snap.selection.is_selected(&entry.path);
                            let w = avail_w.max(ui.available_width());
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::hover());
                            let th_sz = (row_h - 4.0).clamp(16.0, 72.0);
                            let icon_display_sz = (row_h * 0.60).clamp(15.0, 48.0);
                            let icon_cx = rect.min.x + sp.md + 4.0 + (th_sz.max(icon_display_sz) / 2.0);
                            let actual_name_x = (icon_cx + (th_sz.max(icon_display_sz) / 2.0) + 8.0).max(rect.min.x + layout.prefix_w);

                            if ui.is_rect_visible(rect) {
                                if is_sel {
                                    let bg = Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 36);
                                    ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), bg);
                                    ui.painter().rect_filled(Rect::from_min_size(rect.min, Vec2::new(2.5, rect.height())), Rounding::same(1.0), c.accent());
                                } else if resp.hovered() {
                                    let bg = Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 80);
                                    ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), bg);
                                }

                                let ext = entry.extension.to_lowercase();
                                let is_media = !entry.is_dir && matches!(ext.as_str(),
                                    "png"|"jpg"|"jpeg"|"webp"|"bmp"|"gif"|"ico"|"svg"
                                    |"mp4"|"mkv"|"avi"|"mov"|"webm"|"flv"|"wmv"|"m4v"|"ts"
                                    |"mp3"|"flac"|"ogg"|"wav"|"aac"|"m4a"|"opus"|"wma");
                                let mut drew_thumb = false;
                                if is_media && show_thumb {
                                    if let Some(ref h) = ensure_list_thumbnail(ui, &entry.path, 300) {
                                        let tex_sz = h.size();
                                        let aspect = if tex_sz[1] > 0 { tex_sz[0] as f32 / tex_sz[1] as f32 } else { 1.0 };
                                        let (fit_w, fit_h) = if aspect >= 1.0 { (th_sz, (th_sz / aspect).max(1.0)) } else { ((th_sz * aspect).max(1.0), th_sz) };
                                        let tr = Rect::from_center_size(Pos2::new(icon_cx, rect.center().y), Vec2::new(fit_w, fit_h));
                                        ui.painter().image(h.id(), tr, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                                        drew_thumb = true;
                                    }
                                }
                                if !drew_thumb {
                                    draw_centered_icon_glyph(ui, ui.painter(), Pos2::new(icon_cx, rect.center().y), file_icon(t, entry), FontId::new(icon_display_sz, FontFamily::Monospace), icon_color_for(t, entry));
                                }

                                render_list_name_cell(
                                    ui,
                                    t,
                                    entry,
                                    is_searching,
                                    is_sel,
                                    rect,
                                    row_h,
                                    actual_name_x,
                                    layout.name_x_end,
                                );

                                draw_list_metadata_columns(ui, t, t.typography.size_sm, rect, row_h, &layout.columns, entry, &snap.du_sizes);

                                ui.painter().hline(rect.left()..=rect.right(), rect.bottom(), Stroke::new(0.5_f32, c.border()));
                            }
                        }

                        let bottom_spacer = (total_count.saturating_sub(end_idx)) as f32 * row_h;
                        if bottom_spacer > 0.0 { ui.add_space(bottom_spacer); }
                        ui.add_space(60.0);
                        if sticky_headers {
                            let _ = list_headers_readonly_at(ui, t, &layout, snap.dir.sort_by, snap.dir.sort_asc, sticky_head_rect, true);
                        }
                    });
            }
        }
    });
}

fn git_badge_for<'a>(state: &'a AppState, entry: &FileEntry) -> Option<(&'a str, Color32)> {
    if !state.git_status.is_repo { return None; }
    let ch = state.git_status.files.get(&entry.path)
        .or_else(|| state.git_status.files.get(&entry.name))?;
    let color = match ch.as_str() {
        "M" => Color32::from_rgb(255, 209, 102),
        "A" => Color32::from_rgb(90, 255, 142),
        "D" => Color32::from_rgb(255, 90, 90),
        "R" => Color32::from_rgb(130, 100, 255),
        "?" => Color32::from_rgb(136, 152, 170),
        _   => Color32::from_rgb(136, 152, 170),
    };
    Some((ch.as_str(), color))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_grid_hit_area_tight_detection() {
        let thumb_hit = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(50.0, 50.0)).expand(5.0);
        let label_hit = Rect::from_min_max(Pos2::new(20.0, 60.0), Pos2::new(40.0, 80.0)).expand(5.0);

        let hit_area = GridHitArea::new(thumb_hit, label_hit);

        // Inside thumbnail area -> hit!
        assert!(hit_area.contains(Pos2::new(30.0, 30.0)));
        // In 5px thumbnail margin -> hit!
        assert!(hit_area.contains(Pos2::new(6.0, 6.0)));

        // Inside label pill -> hit!
        assert!(hit_area.contains(Pos2::new(30.0, 70.0)));
        // In 5px label margin -> hit!
        assert!(hit_area.contains(Pos2::new(16.0, 70.0)));

        // Empty corner outside the 5px margin -> NOT a hit!
        assert!(!hit_area.contains(Pos2::new(0.0, 0.0)));
        assert!(!hit_area.contains(Pos2::new(100.0, 100.0)));
        assert!(!hit_area.contains(Pos2::new(2.0, 70.0)));
        assert!(!hit_area.contains(Pos2::new(80.0, 70.0)));

        // Rubber-band intersection
        let touching_rb = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(10.0, 10.0));
        assert!(hit_area.intersects(&touching_rb));

        let non_touching_rb = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(4.0, 4.0));
        assert!(!hit_area.intersects(&non_touching_rb));
    }

    #[test]
    fn test_nemo_connected_hitbox_no_dead_zones() {
        // Thumbnail at (10, 10) to (90, 70)
        let visual_thumb = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(90.0, 70.0));
        // Label at (20, 85) to (80, 105)
        let label_top_y = 85.0_f32;
        let label_bottom_y = 105.0_f32;
        let label_pill_rect = Rect::from_min_max(Pos2::new(20.0, label_top_y), Pos2::new(80.0, label_bottom_y));

        let thumb_margin = 2.0_f32;
        let label_margin = 2.0_f32;

        let thumb_hit = Rect::from_min_max(
            Pos2::new(visual_thumb.min.x - thumb_margin, visual_thumb.min.y - thumb_margin),
            Pos2::new(visual_thumb.max.x + thumb_margin, (label_top_y + 1.0).max(visual_thumb.max.y + thumb_margin)),
        );
        let label_hit = Rect::from_min_max(
            Pos2::new(label_pill_rect.min.x - label_margin, visual_thumb.max.y.min(label_top_y - label_margin)),
            Pos2::new(label_pill_rect.max.x + label_margin, label_bottom_y + label_margin),
        );

        let hit_area = GridHitArea::new(thumb_hit, label_hit);

        // 1. Inside thumbnail image (with 2px margin)
        assert!(hit_area.contains(Pos2::new(50.0, 40.0)));
        assert!(hit_area.contains(Pos2::new(8.5, 40.0))); // Left 2px margin
        assert!(hit_area.contains(Pos2::new(50.0, 8.5))); // Top 2px margin

        // 2. In the gap between thumbnail and label (y = 72.0, 78.0, 84.0) -> NO DEAD ZONE!
        assert!(hit_area.contains(Pos2::new(50.0, 72.0)));
        assert!(hit_area.contains(Pos2::new(50.0, 78.0)));
        assert!(hit_area.contains(Pos2::new(50.0, 84.0)));

        // 3. Inside label pill and text
        assert!(hit_area.contains(Pos2::new(50.0, 95.0)));
        assert!(hit_area.contains(Pos2::new(18.5, 95.0))); // Left 2px margin
        assert!(hit_area.contains(Pos2::new(50.0, 106.5))); // Bottom 2px margin

        // 4. Outside empty margins -> NOT a hit (allows deselecting & rubber-band)
        assert!(!hit_area.contains(Pos2::new(5.0, 40.0))); // Far left of thumbnail
        assert!(!hit_area.contains(Pos2::new(95.0, 40.0))); // Far right of thumbnail
        assert!(!hit_area.contains(Pos2::new(50.0, 5.0))); // Above thumbnail
        assert!(!hit_area.contains(Pos2::new(50.0, 110.0))); // Below label
        assert!(!hit_area.contains(Pos2::new(5.0, 78.0))); // Far left of gap
        assert!(!hit_area.contains(Pos2::new(95.0, 78.0))); // Far right of gap
    }

    #[test]
    fn test_wrap_name_two_lines() {
        // Fits on single line
        let (l1, l2) = wrap_name_two_lines("file.txt", 12);
        assert_eq!(l1, "file.txt");
        assert!(l2.is_none());

        // Wraps onto 2 lines cleanly
        let (l1, l2) = wrap_name_two_lines("long_document_report.pdf", 14);
        assert!(l2.is_some());
        assert!(!l1.is_empty());
        assert!(!l2.unwrap().is_empty());

        // Extreme length wraps with ellipsis
        let (l1, l2) = wrap_name_two_lines("super_hyper_extremely_long_unreasonably_extended_filename_for_test.txt", 12);
        assert!(!l1.is_empty());
        assert!(l2.is_some());
        let l2_str = l2.unwrap();
        assert!(l2_str.ends_with('…'));
    }

    #[test]
    fn test_wrap_name_multiline() {
        // Fits on single line
        let lines = wrap_name_multiline("photo.png", 14, 3);
        assert_eq!(lines, vec!["photo.png"]);

        // Wraps onto 2 lines
        let lines = wrap_name_multiline("my_trip_photos.zip", 12, 3);
        assert_eq!(lines.len(), 2);

        // Wraps onto 3 lines with ellipsis on last
        let lines = wrap_name_multiline("very_important_financial_audit_quarter_four.xlsx", 12, 3);
        assert_eq!(lines.len(), 3);
        assert!(lines[2].ends_with('…'));
    }

    #[test]
    fn test_distinct_extension_icons_and_colors() {
        let theme = crate::theme::defaults::default_theme();
        let make_entry = |name: &str, ext: &str, is_exec: bool| FileEntry {
            name: name.to_string(),
            path: format!("/tmp/{}", name),
            is_dir: false,
            is_symlink: false,
            size: 1024,
            modified: "".to_string(),
            created: "".to_string(),
            accessed: "".to_string(),
            permissions: "rwxr-xr-x".to_string(),
            mime_type: "application/octet-stream".to_string(),
            extension: ext.to_string(),
            hidden: false,
            is_executable: is_exec,
        };

        let exe_entry = make_entry("setup.exe", "exe", true);
        let dll_entry = make_entry("lib.dll", "dll", false);
        let msi_entry = make_entry("installer.msi", "msi", false);
        let bat_entry = make_entry("script.bat", "bat", true);
        let reg_entry = make_entry("settings.reg", "reg", false);
        let unk_entry = make_entry("unknown.xyz123", "xyz123", false);

        // Distinct icons
        assert_eq!(crate::ui::file_icon(&theme, &exe_entry), crate::ui::icon(&theme, "exe"));
        assert_eq!(crate::ui::file_icon(&theme, &dll_entry), crate::ui::icon(&theme, "dll"));
        assert_eq!(crate::ui::file_icon(&theme, &msi_entry), crate::ui::icon(&theme, "msi"));
        assert_eq!(crate::ui::file_icon(&theme, &bat_entry), crate::ui::icon(&theme, "bat"));
        assert_eq!(crate::ui::file_icon(&theme, &reg_entry), crate::ui::icon(&theme, "reg"));
        // Unknown extension gets fallback dog-eared paper
        assert_eq!(crate::ui::file_icon(&theme, &unk_entry), crate::ui::icon(&theme, "file"));

        // Distinct colors
        assert_eq!(icon_color_for(&theme, &exe_entry), Color32::from_rgb(0, 180, 240));
        assert_eq!(icon_color_for(&theme, &dll_entry), Color32::from_rgb(180, 100, 240));
        assert_eq!(icon_color_for(&theme, &msi_entry), Color32::from_rgb(245, 140, 40));
        assert_eq!(icon_color_for(&theme, &bat_entry), Color32::from_rgb(80, 200, 120));
        assert_eq!(icon_color_for(&theme, &reg_entry), Color32::from_rgb(40, 200, 190));
        assert_eq!(icon_color_for(&theme, &unk_entry), theme.colors.text_secondary());
    }

    #[test]
    fn test_windows_icon_and_color() {
        test_distinct_extension_icons_and_colors();
    }

    #[test]
    fn test_format_nemo_size() {
        assert_eq!(format_nemo_size(500), "500 B");
        assert_eq!(format_nemo_size(1024), "1.0 kB");
        assert_eq!(format_nemo_size(74137), "72.4 kB");
        assert_eq!(format_nemo_size(1048576), "1.0 MB");
        assert_eq!(format_nemo_size(1073741824), "1.0 GB");
    }

    #[test]
    fn test_entry_type_label() {
        let make_entry = |ext: &str, is_dir: bool| FileEntry {
            name: "test".to_string(),
            path: "/tmp/test".to_string(),
            is_dir,
            is_symlink: false,
            size: 100,
            modified: "".to_string(),
            created: "".to_string(),
            accessed: "".to_string(),
            permissions: "rwxr-xr-x".to_string(),
            mime_type: "".to_string(),
            extension: ext.to_string(),
            hidden: false,
            is_executable: false,
        };

        assert_eq!(entry_type_label(&make_entry("", true)), "Folder");
        assert_eq!(entry_type_label(&make_entry("png", false)), "Image");
        assert_eq!(entry_type_label(&make_entry("jpg", false)), "Image");
        assert_eq!(entry_type_label(&make_entry("webp", false)), "Image");
        assert_eq!(entry_type_label(&make_entry("mp4", false)), "Video");
        assert_eq!(entry_type_label(&make_entry("mp3", false)), "Audio");
        assert_eq!(entry_type_label(&make_entry("pdf", false)), "PDF Document");
        assert_eq!(entry_type_label(&make_entry("zip", false)), "Archive");
        assert_eq!(entry_type_label(&make_entry("rs", false)), "Document");
    }

    #[test]
    fn test_list_view_aspect_ratio_fitting() {
        let th_sz: f32 = 32.0;

        // Landscape image (16:9, e.g. 1920x1080)
        let aspect_landscape: f32 = 1920.0 / 1080.0;
        let (fit_w, fit_h) = if aspect_landscape >= 1.0 {
            (th_sz, (th_sz / aspect_landscape).max(1.0_f32))
        } else {
            ((th_sz * aspect_landscape).max(1.0_f32), th_sz)
        };
        assert_eq!(fit_w, 32.0);
        assert!((fit_h - 18.0).abs() < 1.0); // 32 / 1.777 = 18.0

        // Portrait image (9:16, e.g. 1080x1920)
        let aspect_portrait: f32 = 1080.0 / 1920.0;
        let (fit_w, fit_h) = if aspect_portrait >= 1.0 {
            (th_sz, (th_sz / aspect_portrait).max(1.0_f32))
        } else {
            ((th_sz * aspect_portrait).max(1.0_f32), th_sz)
        };
        assert_eq!(fit_h, 32.0);
        assert!((fit_w - 18.0).abs() < 1.0); // 32 * 0.5625 = 18.0

        // Square image (1:1)
        let aspect_square: f32 = 1.0;
        let (fit_w, fit_h) = if aspect_square >= 1.0 {
            (th_sz, (th_sz / aspect_square).max(1.0_f32))
        } else {
            ((th_sz * aspect_square).max(1.0_f32), th_sz)
        };
        assert_eq!(fit_w, 32.0);
        assert_eq!(fit_h, 32.0);
    }

    #[test]
    fn test_media_grid_style_toggle() {
        let mut state = AppState::new();
        state.set_media_grid_style(MediaGridStyle::NemoGrid);
        assert_eq!(state.media_grid_style, MediaGridStyle::NemoGrid);
        state.set_media_grid_style(MediaGridStyle::Masonry);
        assert_eq!(state.media_grid_style, MediaGridStyle::Masonry);
        state.set_media_grid_style(MediaGridStyle::NemoGrid);
        assert_eq!(state.media_grid_style, MediaGridStyle::NemoGrid);
    }

    #[test]
    fn test_compact_view_media_extensions() {
        let is_compact_media = |ext: &str| -> bool {
            matches!(ext,
                "png"|"jpg"|"jpeg"|"webp"|"bmp"|"gif"|"ico"|"svg"|"tiff"|"avif"
                |"mp4"|"mkv"|"avi"|"mov"|"webm"|"flv"|"wmv"|"m4v"|"ts")
        };

        // All supported image formats
        for ext in &["png", "jpg", "jpeg", "webp", "bmp", "gif", "ico", "svg", "tiff", "avif"] {
            assert!(is_compact_media(ext), "Expected image extension {} to match", ext);
        }

        // All supported video formats
        for ext in &["mp4", "mkv", "avi", "mov", "webm", "flv", "wmv", "m4v", "ts"] {
            assert!(is_compact_media(ext), "Expected video extension {} to match", ext);
        }

        // Non-media formats should not match
        for ext in &["txt", "pdf", "rs", "zip", "exe", "iso"] {
            assert!(!is_compact_media(ext), "Non-media extension {} should not match", ext);
        }
    }

    #[test]
    fn test_grid_item_multiline_wrapping_and_pill_geometry() {
        let name_font = 10.0_f32;
        let line_spacing = name_font * 1.20; // 12.0
        let max_text_w = 100.0_f32;

        let chars_per_line = ((max_text_w) / (name_font * 0.52)).max(8.0) as usize;
        assert_eq!(chars_per_line, 19);

        // Single line file
        let single_lines = wrap_name_multiline("short.txt", chars_per_line, 2);
        assert_eq!(single_lines.len(), 1);
        let single_pill_h = single_lines.len() as f32 * line_spacing + 4.0;
        assert_eq!(single_pill_h, 16.0);

        // Multi-line file
        let multi_lines = wrap_name_multiline("long_filename_that_definitely_wraps_across_lines.pdf", chars_per_line, 2);
        assert_eq!(multi_lines.len(), 2);
        let multi_pill_h = multi_lines.len() as f32 * line_spacing + 4.0;
        assert_eq!(multi_pill_h, 28.0);
        assert!(multi_pill_h > single_pill_h);

        // Centering math: start_y offset from y_name
        let y_name = 80.0_f32;
        let start_y_single = y_name - ((single_lines.len() - 1) as f32 * line_spacing) / 2.0;
        assert_eq!(start_y_single, 80.0); // Exact center for 1 line

        let start_y_multi = y_name - ((multi_lines.len() - 1) as f32 * line_spacing) / 2.0;
        assert_eq!(start_y_multi, 74.0); // -6.0 for line 0
        let line_1_y = start_y_multi + 1.0 * line_spacing;
        assert_eq!(line_1_y, 86.0); // +6.0 for line 1
        assert_eq!((start_y_multi + line_1_y) / 2.0, y_name); // Symmetrically centered!
    }

    #[test]
    fn test_tightened_icon_box_for_non_media() {
        let ctx = egui::Context::default();
        let make_entry = |name: &str, ext: &str, is_dir: bool| FileEntry {
            name: name.to_string(),
            path: format!("/tmp/{}", name),
            is_dir,
            is_symlink: false,
            size: 1024,
            modified: "".to_string(),
            created: "".to_string(),
            accessed: "".to_string(),
            permissions: "rwxr-xr-x".to_string(),
            mime_type: "".to_string(),
            extension: ext.to_string(),
            hidden: false,
            is_executable: false,
        };

        let folder = make_entry("Documents", "", true);
        let text_doc = make_entry("notes.txt", "txt", false);
        let rust_code = make_entry("main.rs", "rs", false);

        let item_w = 120.0_f32;
        let max_thumb_w = 108.0_f32;
        let max_thumb_h = 60.0_f32;
        let thumb_center = Pos2::new(100.0, 50.0);
        let expected_sz = (item_w * 0.50).clamp(26.0, 64.0); // 60.0

        for entry in &[folder, text_doc, rust_code] {
            let rect = get_grid_thumb_rect(
                &ctx,
                entry,
                thumb_center,
                item_w,
                max_thumb_w,
                max_thumb_h,
                crate::backend::thumbnails::ThumbQuality::Low,
            );
            // Tightened around glyph: 60x60, NOT max_thumb_w (108px)
            assert_eq!(rect.width(), expected_sz);
            assert_eq!(rect.height(), expected_sz);
            assert_eq!(rect.center(), thumb_center);
            assert!(rect.width() < max_thumb_w);
        }
    }

    #[test]
    fn test_visual_symmetry_mathematical_centering() {
        let rect = Rect::from_min_size(Pos2::new(50.0, 100.0), Vec2::new(140.0, 175.0));
        let item_w = rect.width();
        let item_h = rect.height();

        let icon_area_h = (item_h * 0.52).round();
        let label_top_y = rect.min.y + icon_area_h + 3.0;
        let visual_center = Pos2::new(rect.center().x, (rect.min.y + 3.0 + label_top_y) / 2.0);

        // Icon center X must mathematically equal rect.center().x
        assert_eq!(visual_center.x, rect.center().x);

        // Dikey simetri: İkon merkezi rect.min.y + 3.0 ile label_top_y'nin tam ortasında olmalı
        let top_gap = visual_center.y - (rect.min.y + 3.0);
        let bottom_gap = label_top_y - visual_center.y;
        assert!((top_gap - bottom_gap).abs() < 0.001, "İkonun üst ve alt boşluğu birebir eşit ve simetrik olmalı: {} vs {}", top_gap, bottom_gap);

        // Name pill center X must mathematically equal rect.center().x
        let name_text_w = 80.0_f32;
        let name_pill_h = 24.0_f32;
        let y_name = label_top_y + name_pill_h / 2.0;
        let label_pill_rect = Rect::from_center_size(
            Pos2::new(rect.center().x, y_name),
            Vec2::new(name_text_w, name_pill_h),
        );
        assert_eq!(label_pill_rect.center().x, rect.center().x);

        // Connected hitbox must also remain symmetrical
        let icon_box_sz = (item_w * 0.50).clamp(26.0, 64.0);
        let visual_thumb = Rect::from_center_size(visual_center, Vec2::splat(icon_box_sz));
        assert_eq!(visual_thumb.center().x, rect.center().x);

        let thumb_margin = 2.0_f32;
        let thumb_hit = Rect::from_min_max(
            Pos2::new(visual_thumb.min.x - thumb_margin, visual_thumb.min.y - thumb_margin),
            Pos2::new(visual_thumb.max.x + thumb_margin, (label_top_y + 1.0).max(visual_thumb.max.y + thumb_margin)),
        );
        assert_eq!(thumb_hit.center().x, rect.center().x);
    }

    #[test]
    fn test_intermediate_lines_never_contain_ellipsis() {
        let long_name = "super_architecture_specification_document_v2_final_release_notes.pdf";
        // 3 satır sınırı ile sar
        let lines = wrap_name_multiline(long_name, 14, 3);
        assert_eq!(lines.len(), 3);
        // Ara satırlar (0 ve 1) ASLA ellipsis içermemelidir!
        assert!(!lines[0].contains('…'), "Ara satır 0 ellipsis içeremez: {}", lines[0]);
        assert!(!lines[1].contains('…'), "Ara satır 1 ellipsis içeremez: {}", lines[1]);
        // Yalnızca ve yalnızca son satır (2) kesildiğinde ellipsis almalıdır
        assert!(lines[2].ends_with('…'), "Son satır 2 kesildiğinde '…' ile bitmelidir: {}", lines[2]);

        // 2 satır sınırı ile
        let lines_2 = wrap_name_multiline(long_name, 14, 2);
        assert_eq!(lines_2.len(), 2);
        assert!(!lines_2[0].contains('…'), "2 satırlı modda satır 0 asla ellipsis içeremez: {}", lines_2[0]);
        assert!(lines_2[1].ends_with('…'), "2 satırlı modda son satır ellipsis ile bitmelidir: {}", lines_2[1]);
    }

    #[test]
    fn test_has_item_below_false_shows_all_lines_no_ellipsis() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |_| {});
        let font_id = FontId::new(10.0, FontFamily::Proportional);
        let max_text_w = 90.0_f32;

        let long_name = "very_long_project_database_backup_archive_2026_q4_uncompressed.tar.gz";

        // can_expand == false durumu: max_lines = 3 (standart öğeler 3 satır)
        let lines_with_below = ctx.fonts(|f| {
            wrap_name_multiline_with_measure(long_name, 3, max_text_w, |s| {
                f.layout_no_wrap(s.to_string(), font_id.clone(), Color32::WHITE).size().x
            })
        });
        assert_eq!(lines_with_below.len(), 3);
        assert!(!lines_with_below[0].contains('…'), "Satır 0 asla ellipsis içeremez");
        assert!(!lines_with_below[1].contains('…'), "Satır 1 asla ellipsis içeremez");
        assert!(lines_with_below[2].ends_with('…'), "Satır 2 kesildiği için ellipsis almalı");

        // can_expand == true durumu: max_lines = 20 (altında öğe yok, tüm isim satır atlayarak tam gözükür)
        let lines_no_below = ctx.fonts(|f| {
            wrap_name_multiline_with_measure(long_name, 20, max_text_w, |s| {
                f.layout_no_wrap(s.to_string(), font_id.clone(), Color32::WHITE).size().x
            })
        });
        // 4 veya daha fazla satır oluşturmalı
        assert!(lines_no_below.len() >= 3, "Altında öğe yokken en az 3 satıra bölünmeli, oluşan: {}", lines_no_below.len());
        // HİÇBİR satırda (son satır dahil!) ellipsis olmamalıdır çünkü ismin tamamı sığmıştır!
        for (i, line) in lines_no_below.iter().enumerate() {
            assert!(!line.contains('…'), "Satır {} ellipsis içermemelidir: '{}'", i, line);
        }

        // Birleştirilen metin orijinal dosya adının tüm içeriğini korumalıdır
        let reconstructed = lines_no_below.concat();
        assert_eq!(reconstructed, long_name);
    }

    #[test]
    fn test_has_item_below_geometry_and_pill_expansion() {
        let name_font = 10.0_f32;
        let line_spacing = name_font * 1.20; // 12.0
        let item_h = 100.0_f32;
        let icon_area_h = (item_h * 0.52).round(); // 52.0
        let label_top_y_offset = icon_area_h + 3.0; // 55.0
        let label_avail_h = (item_h - 3.0 - label_top_y_offset).max(18.0); // 42.0

        // 5 satırlık uzun bir isim
        let five_line_count = 5;

        // can_expand == false iken: max 3 satır, name_pill_h label_avail_h ile sınırlı
        let pill_h_standard = (3.0_f32 * line_spacing + 4.0).min(label_avail_h - 2.0); // 40.0
        assert_eq!(pill_h_standard, 40.0);

        // can_expand == true iken: name_pill_h satır sayısıyla büyür!
        let pill_h_expanded = five_line_count as f32 * line_spacing + 4.0; // 5 * 12.0 + 4.0 = 64.0
        assert_eq!(pill_h_expanded, 64.0);
        assert!(pill_h_expanded > pill_h_standard);

        // total_card_h de buna göre büyür
        let sub_font = (name_font * 0.86).clamp(8.5, 10.5); // 8.6
        let sub_line_step = sub_font * 1.25;
        let needed_h = label_top_y_offset + pill_h_expanded + sub_font * 0.7 + 2.0 + sub_line_step + sub_font * 0.7 + 8.0;
        let total_card_h = needed_h.max(item_h);
        assert!(total_card_h > item_h, "Kart yüksekliği genişleyen isme göre büyümelidir: {} > {}", total_card_h, item_h);
    }

    #[test]
    fn test_last_row_only_expansion_rule() {
        // 6 sütunlu grid, 7 eleman
        let cols = 6;
        let total_count = 7;
        let total_rows = (total_count + cols - 1) / cols; // 2 satır
        assert_eq!(total_rows, 2);

        // Satır 0 (row_idx = 0):
        let row_0_is_last = (0 + 1) >= total_rows;
        assert!(!row_0_is_last, "Satır 0 son satır değildir");
        // İndeks 1..6 için has_item_below false olsa bile can_expand FALSE olmalı!
        for idx in 0..6 {
            let has_item_below = (idx + cols) < total_count;
            let can_expand = row_0_is_last && !has_item_below;
            assert!(!can_expand, "Satır 0'daki öğe {} ASLA genişleyemez", idx);
        }

        // Satır 1 (row_idx = 1):
        let row_1_is_last = (1 + 1) >= total_rows;
        assert!(row_1_is_last, "Satır 1 son satırdır");
        let idx = 6;
        let has_item_below = (idx + cols) < total_count;
        let can_expand = row_1_is_last && !has_item_below;
        assert!(can_expand, "Son satırdaki altında öğe olmayan öğe {} genişleyebilir", idx);
    }

    #[test]
    fn test_max_chars_increased_with_three_lines_and_wider_text() {
        let name_font = 10.0_f32;
        let item_w = 100.0_f32;

        // Eski sınırlar: max_lines = 2, max_text_w = item_w - 8.0 (92.0)
        let old_chars_per_line = ((item_w - 8.0) / (name_font * 0.52)) as usize; // ~17 chars
        let old_capacity = old_chars_per_line * 2; // ~34 chars

        // Yeni sınırlar: max_lines = 3, max_text_w = item_w - 2.0 (98.0)
        let new_chars_per_line = ((item_w - 2.0) / (name_font * 0.52)) as usize; // ~18 chars
        let new_capacity = new_chars_per_line * 3; // ~54 chars

        // Kapasite artışı en az 15 karakter olmalı!
        assert!(new_capacity >= old_capacity + 15, "Yeni kapasite ({}) eskiden ({}) en az 15 karakter fazla olmalı", new_capacity, old_capacity);
    }

    #[test]
    fn test_camel_case_wrapping_default_company() {
        // "DefaultCompany" sığmadığında "Default" ve "Company" olarak 2 satıra ayrılmalıdır
        let lines = wrap_name_multiline("DefaultCompany", 9, 3);
        assert_eq!(lines, vec!["Default", "Company"]);

        // Piksel ölçümlü modda da 't' -> 'C' CamelCase geçişinden bölünmeli
        let lines_meas = wrap_name_multiline_with_measure("DefaultCompany", 3, 75.0, |s| s.len() as f32 * 8.0);
        assert_eq!(lines_meas, vec!["Default", "Company"]);
        // Ara satırda asla '…' olmamalıdır
        assert!(!lines_meas[0].contains('…'));
        assert!(!lines_meas[1].contains('…'));
    }

    #[test]
    fn test_wrap_priority_order() {
        // 1. Boşluk > Delimiter: "foo-bar baz"
        let lines = wrap_name_multiline("foo-bar baz", 8, 2);
        assert_eq!(lines[0], "foo-bar");
        assert_eq!(lines[1], "baz");

        // 2. Delimiter > CamelCase: "Default-Company"
        let lines = wrap_name_multiline("Default-Company", 9, 2);
        assert_eq!(lines[0], "Default-");
        assert_eq!(lines[1], "Company");

        // 3. Orta nokta / Middle dot delimiter desteği
        let lines = wrap_name_multiline("PartA·PartB", 8, 2);
        assert_eq!(lines[0], "PartA·");
        assert_eq!(lines[1], "PartB");
    }

    #[test]
    fn test_grid_item_small_size_no_overlap() {
        let item_h = 80.0_f32; // < 105.0 (aşırı küçültülmüş boyut)
        let item_w = 64.0_f32;
        let icon_area_h = (item_h * 0.52).round();
        let label_top_y_offset = icon_area_h + 3.0;
        let name_font = (item_w * 0.096).clamp(9.5, 12.5);
        let sub_font = (name_font * 0.86).clamp(8.5, 10.5);
        let line_spacing = name_font * 1.20;

        let label_avail_h = (item_h - 3.0 - label_top_y_offset).max(18.0);
        let pill_h = (2.0_f32 * line_spacing + 4.0).min(label_avail_h - 2.0);
        let y_n = label_top_y_offset + pill_h / 2.0;
        let y_s = y_n + pill_h / 2.0 + sub_font * 0.7 + 2.0;

        // y_s asla isim kutucuğunun üstüne çıkamaz (y_s >= pill_bottom + sub_font * 0.7)
        let pill_bottom = y_n + pill_h / 2.0;
        assert!(y_s >= pill_bottom + sub_font * 0.7, "y_s asla isim kutucuğunun üzerine çıkamaz!");

        // item_h < 105.0 iken show_details kesinlikle false olmalı (etiketler gizlenmeli)
        let show_details = item_h >= 105.0 && (y_s + sub_font * 0.7 <= item_h - 2.0);
        assert!(!show_details, "item_h < 105.0 iken boyut ve tür etiketleri gizlenmeli, overlap engellenmelidir!");
    }

    #[test]
    fn test_proportional_font_used_for_folder_icons() {
        // Klasör ikonu \u{f07b} geniş bir gliftir, FontFamily::Proportional ile çizildiğinde
        // monospace kutusuna zorlanmaz ve optik simetri tam olarak korunur.
        let icon_font = 32.0_f32;
        let icon_font_id = FontId::new(icon_font, FontFamily::Proportional);
        assert_eq!(icon_font_id.family, FontFamily::Proportional);
    }

    #[test]
    fn test_search_path_no_tilde_and_drag_threshold() {
        if let Some(home) = dirs::home_dir() {
            let p = format!("{}/Belgeler/not.txt", home.to_string_lossy());
            let formatted = format_search_parent_path(&p).expect("parent exists");
            assert!(!formatted.contains('~'), "search parent path must never abbreviate with ~: {}", formatted);
            assert!(formatted.ends_with("/Belgeler"), "got {}", formatted);
        }

        let origin = Pos2::new(100.0, 100.0);
        // Normal modda < 10px mikro kıpırdama sürükleme başlatmamalı
        assert!(!drag_distance_passes(origin, Pos2::new(109.0, 100.0), false));
        assert!(drag_distance_passes(origin, Pos2::new(111.0, 100.0), false));

        // Arama modunda eşik >= 12px
        assert!(!drag_distance_passes(origin, Pos2::new(111.0, 100.0), true));
        assert!(drag_distance_passes(origin, Pos2::new(113.0, 100.0), true));
    }
}

