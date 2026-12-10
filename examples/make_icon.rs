//! Renders assets/sleepgo.svg (or `[in.svg]`) to PNG: `cargo run --example make_icon -- <size> <out.png> [in.svg]`.

use resvg::{tiny_skia, usvg};

fn main() {
    let mut args = std::env::args().skip(1);
    let size: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(1024);
    let out = args.next().unwrap_or_else(|| format!("sleepgo-{size}.png"));
    let input = args.next().unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/assets/sleepgo.svg").to_owned());
    let svg = std::fs::read(input).expect("read svg");
    let tree = usvg::Tree::from_data(&svg, &usvg::Options::default()).expect("parse svg");
    let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("pixmap");
    let scale = size as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    pixmap.save_png(&out).expect("write png");
    println!("{out}");
}
