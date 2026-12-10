//! Side-by-side diff viewer, like GoLand's diff window.

use eframe::egui::{self, vec2, Align2, Color32, FontId, RichText, Sense};
use similar::{DiffOp, TextDiff};

use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Equal,
    Deleted,
    Inserted,
    Changed,
}

/// One aligned row: (left line number, text), (right line number, text), kind.
pub type Row = (Option<(u32, String)>, Option<(u32, String)>, Kind);

pub fn rows(left: &str, right: &str) -> Vec<Row> {
    let l: Vec<&str> = left.lines().collect();
    let r: Vec<&str> = right.lines().collect();
    let line = |v: &[&str], i: usize| (i as u32 + 1, v[i].to_owned());
    let mut out = Vec::new();
    for op in TextDiff::from_lines(left, right).ops() {
        match *op {
            DiffOp::Equal { old_index, new_index, len } => {
                for k in 0..len {
                    out.push((Some(line(&l, old_index + k)), Some(line(&r, new_index + k)), Kind::Equal));
                }
            }
            DiffOp::Delete { old_index, old_len, .. } => {
                for k in 0..old_len {
                    out.push((Some(line(&l, old_index + k)), None, Kind::Deleted));
                }
            }
            DiffOp::Insert { new_index, new_len, .. } => {
                for k in 0..new_len {
                    out.push((None, Some(line(&r, new_index + k)), Kind::Inserted));
                }
            }
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                for k in 0..old_len.max(new_len) {
                    out.push(((k < old_len).then(|| line(&l, old_index + k)), (k < new_len).then(|| line(&r, new_index + k)), Kind::Changed));
                }
            }
        }
    }
    out
}

/// Draws `rows` as two aligned columns with change backgrounds.
pub fn side_by_side(ui: &mut egui::Ui, rows: &[Row], left_title: &str, right_title: &str) {
    let c = theme::p();
    let font = FontId::monospace(12.5);
    let row_h = ui.fonts(|f| f.row_height(&font)) + 2.0;
    let changes = rows.iter().filter(|r| r.2 != Kind::Equal).count();
    ui.horizontal(|ui| {
        let half = ui.available_width() / 2.0;
        ui.add_sized([half - 8.0, 20.0], egui::Label::new(RichText::new(left_title).color(c.text_muted)));
        ui.label(RichText::new(right_title).color(c.text_muted));
    });
    ui.label(RichText::new(format!("{changes} differences")).small().color(c.text_muted));
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, row_h, rows.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (left, right, kind) in &rows[range] {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
            let half = rect.width() / 2.0;
            let (lrect, rrect) = (
                egui::Rect::from_min_size(rect.min, vec2(half - 2.0, row_h)),
                egui::Rect::from_min_size(rect.min + vec2(half + 2.0, 0.0), vec2(half - 2.0, row_h)),
            );
            let (lbg, rbg) = match kind {
                Kind::Equal => (Color32::TRANSPARENT, Color32::TRANSPARENT),
                Kind::Deleted => (c.error.gamma_multiply(0.22), c.overlay_bg()),
                Kind::Inserted => (c.overlay_bg(), c.added_lines.gamma_multiply(0.3)),
                Kind::Changed => (c.modified_lines.gamma_multiply(0.3), c.modified_lines.gamma_multiply(0.3)),
            };
            let p = ui.painter();
            p.rect_filled(lrect, 0.0, lbg);
            p.rect_filled(rrect, 0.0, rbg);
            for (side, r) in [(left, lrect), (right, rrect)] {
                if let Some((n, text)) = side {
                    p.text(r.left_center() + vec2(34.0, 0.0), Align2::RIGHT_CENTER, n.to_string(), font.clone(), c.line_number);
                    p.text(r.left_center() + vec2(44.0, 0.0), Align2::LEFT_CENTER, text.replace('\t', "    "), font.clone(), c.editor_text);
                }
            }
        }
    });
}

impl theme::Palette {
    /// Background for the empty side of an inserted/deleted line.
    pub fn overlay_bg(&self) -> Color32 {
        self.hint_bg.gamma_multiply(0.35)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_rows() {
        let r = rows("a\nb\nc\n", "a\nB\nc\nd\n");
        let kinds: Vec<Kind> = r.iter().map(|x| x.2).collect();
        assert_eq!(kinds, [Kind::Equal, Kind::Changed, Kind::Equal, Kind::Inserted]);
        assert_eq!(r[1].0, Some((2, "b".to_owned())));
        assert_eq!(r[1].1, Some((2, "B".to_owned())));
        assert_eq!(r[3].0, None);
    }
}
