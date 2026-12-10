//! Package dependency diagram of the module, from `go list -json ./...`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui::{self, pos2, vec2, Color32, FontId, Rect, Sense, Shape, Stroke};
use serde_json::Value;

use crate::tools;

const NODE_HEIGHT: f32 = 34.0;
const LAYER_GAP: f32 = 80.0;
const NODE_GAP: f32 = 28.0;
const MARGIN: f32 = 24.0;
const NODE_FILL: Color32 = Color32::from_rgb(38, 52, 72);
const NODE_STROKE: Color32 = Color32::from_rgb(60, 203, 235);
const EDGE: Color32 = Color32::from_rgb(110, 125, 145);
const EDGE_HOT: Color32 = Color32::from_rgb(255, 198, 109);

#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub name: String,
    pub import_path: String,
    pub dir: PathBuf,
    pub first_file: Option<PathBuf>,
    pub layer: usize,
}

#[derive(Debug, Default, PartialEq)]
pub struct Graph {
    pub packages: Vec<Package>,
    /// (importer, imported) indices into `packages`.
    pub edges: Vec<(usize, usize)>,
}

#[derive(Default)]
pub struct Diagram {
    pub open: bool,
    graph: Option<Result<Graph, String>>,
    rx: Option<Receiver<Result<Graph, String>>>,
}

impl Diagram {
    pub fn show(&mut self, root: &Path, ctx: &egui::Context) {
        self.open = true;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.graph = None;
        let (root, ctx) = (root.to_owned(), ctx.clone());
        thread::spawn(move || {
            let mut cmd = Command::new(tools::resolve("go"));
            cmd.current_dir(&root).args(["list", "-json", "./..."]);
            let (ok, out, err) = tools::run_capture(&mut cmd);
            let _ = tx.send(if ok { Ok(build_graph(&out)) } else { Err(err.trim().to_owned()) });
            ctx.request_repaint();
        });
    }

    /// Returns a file to open when a package is clicked.
    pub fn ui(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        if let Some(graph) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.graph = Some(graph);
            self.rx = None;
        }
        let mut open_file = None;
        let mut open = self.open;
        egui::Window::new("Package Diagram").collapsible(false).open(&mut open).default_size([760.0, 520.0]).resizable(true).show(ctx, |ui| {
            match &self.graph {
                None => {
                    ui.spinner();
                }
                Some(Err(e)) => {
                    ui.colored_label(Color32::from_rgb(240, 90, 90), e);
                }
                Some(Ok(graph)) if graph.packages.is_empty() => {
                    ui.label("No packages");
                }
                Some(Ok(graph)) => {
                    ui.label(egui::RichText::new("Arrows point from a package to the packages it imports. Click to open.").weak());
                    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| open_file = draw(ui, graph));
                }
            }
        });
        self.open = open;
        open_file
    }
}

fn draw(ui: &mut egui::Ui, graph: &Graph) -> Option<PathBuf> {
    let font = FontId::proportional(13.0);
    let widths: Vec<f32> =
        graph.packages.iter().map(|p| ui.fonts(|f| f.layout_no_wrap(p.name.clone(), font.clone(), Color32::WHITE).size().x) + 28.0).collect();
    let layers = graph.packages.iter().map(|p| p.layer).max().unwrap_or(0) + 1;
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); layers];
    for (i, p) in graph.packages.iter().enumerate() {
        rows[p.layer].push(i);
    }
    let row_width = |row: &Vec<usize>| row.iter().map(|&i| widths[i] + NODE_GAP).sum::<f32>() - NODE_GAP;
    let total_width = rows.iter().map(row_width).fold(0.0, f32::max) + 2.0 * MARGIN;
    let total_height = layers as f32 * (NODE_HEIGHT + LAYER_GAP) - LAYER_GAP + 2.0 * MARGIN;
    let (area, _) = ui.allocate_exact_size(vec2(total_width.max(ui.available_width()), total_height), Sense::hover());

    // Center each layer horizontally.
    let mut rects = vec![Rect::NOTHING; graph.packages.len()];
    for (layer, row) in rows.iter().enumerate() {
        let mut x = area.center().x - row_width(row) / 2.0;
        let y = area.top() + MARGIN + layer as f32 * (NODE_HEIGHT + LAYER_GAP);
        for &i in row {
            rects[i] = Rect::from_min_size(pos2(x, y), vec2(widths[i], NODE_HEIGHT));
            x += widths[i] + NODE_GAP;
        }
    }

    let hovered = ui.input(|i| i.pointer.hover_pos()).and_then(|p| rects.iter().position(|r| r.contains(p)));
    let painter = ui.painter();
    for &(from, to) in &graph.edges {
        let hot = hovered == Some(from) || hovered == Some(to);
        let color = if hot { EDGE_HOT } else { EDGE };
        let (a, b) = (rects[from].center_bottom(), rects[to].center_top());
        let bend = (b.y - a.y).abs() * 0.5;
        let curve = egui::epaint::CubicBezierShape::from_points_stroke(
            [a, a + vec2(0.0, bend), b - vec2(0.0, bend), b],
            false,
            Color32::TRANSPARENT,
            Stroke::new(if hot { 2.0_f32 } else { 1.2 }, color),
        );
        painter.add(curve);
        painter.add(Shape::convex_polygon(vec![b, b + vec2(-5.0, -9.0), b + vec2(5.0, -9.0)], color, Stroke::NONE));
    }
    let mut clicked = None;
    for (i, p) in graph.packages.iter().enumerate() {
        let r = rects[i];
        let response = ui.interact(r, ui.id().with(("pkg", i)), Sense::click());
        let stroke = if hovered == Some(i) { Stroke::new(2.0_f32, EDGE_HOT) } else { Stroke::new(1.2_f32, NODE_STROKE) };
        painter.rect(r, 8.0, NODE_FILL, stroke, egui::StrokeKind::Inside);
        painter.text(r.center(), egui::Align2::CENTER_CENTER, &p.name, font.clone(), Color32::WHITE);
        let response = response.on_hover_text(&p.import_path);
        if response.clicked() {
            clicked = p.first_file.clone();
        }
    }
    clicked
}

/// Parses the concatenated JSON objects printed by `go list -json`.
pub fn build_graph(out: &str) -> Graph {
    let packages: Vec<Value> = serde_json::Deserializer::from_str(out).into_iter::<Value>().filter_map(Result::ok).collect();
    let index: HashMap<&str, usize> = packages.iter().enumerate().filter_map(|(i, p)| Some((p["ImportPath"].as_str()?, i))).collect();
    let module = packages.first().and_then(|p| p["Module"]["Path"].as_str()).unwrap_or_default();
    let mut edges = Vec::new();
    for (i, p) in packages.iter().enumerate() {
        for import in p["Imports"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if let Some(&j) = index.get(import) {
                edges.push((i, j));
            }
        }
    }
    // Longest path from the top: a package sits below everything that imports it.
    let mut layer = vec![0usize; packages.len()];
    for _ in 0..packages.len() {
        let mut changed = false;
        for &(from, to) in &edges {
            if layer[to] < layer[from] + 1 {
                layer[to] = layer[from] + 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let packages = packages
        .iter()
        .zip(layer)
        .map(|(p, layer)| {
            let import_path = p["ImportPath"].as_str().unwrap_or_default().to_owned();
            let dir = PathBuf::from(p["Dir"].as_str().unwrap_or_default());
            let name = match import_path.strip_prefix(module).map(|s| s.trim_start_matches('/')) {
                Some("") => format!("{} (root)", p["Name"].as_str().unwrap_or("main")),
                Some(rest) => rest.to_owned(),
                None => import_path.clone(),
            };
            let first_file = p["GoFiles"].as_array().and_then(|f| f.first()).and_then(Value::as_str).map(|f| dir.join(f));
            Package { name, import_path, dir, first_file, layer }
        })
        .collect();
    Graph { packages, edges }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_follow_imports() {
        let out = r#"{"ImportPath":"ex/util","Name":"util","Dir":"/m/util","GoFiles":["u.go"],"Module":{"Path":"ex"}}
{"ImportPath":"ex/store","Name":"store","Dir":"/m/store","GoFiles":["s.go"],"Imports":["ex/util","fmt"],"Module":{"Path":"ex"}}
{"ImportPath":"ex","Name":"main","Dir":"/m","GoFiles":["main.go"],"Imports":["ex/store","ex/util"],"Module":{"Path":"ex"}}"#;
        let g = build_graph(out);
        let layer = |name: &str| g.packages.iter().find(|p| p.name == name).unwrap().layer;
        assert_eq!(layer("main (root)"), 0);
        assert_eq!(layer("store"), 1);
        assert_eq!(layer("util"), 2);
        assert_eq!(g.edges.len(), 3);
        assert_eq!(g.packages[0].first_file, Some(PathBuf::from("/m/util/u.go")));
    }
}
