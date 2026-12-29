//! Writes the app icon as PNG files (for the packages of every system; tools/build_rust.py runs it).
//!     cargo run -p routedock --example make_png -- <folder> <size>...
//! Each size becomes <folder>/<size>.png. A size is one number, or <width>x<height> with the icon in the middle.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((dir, sizes)) = args.split_first() else {
        eprintln!("usage: make_png <folder> <size>...");
        std::process::exit(2);
    };
    std::fs::create_dir_all(dir).unwrap();
    for s in sizes {
        let pixels = |n: &str| n.parse::<u32>().expect("a size in pixels");
        let picture = match s.split_once('x') {
            Some((w, h)) => routedock::icon::png_centered(pixels(w), pixels(h)),
            None => routedock::icon::png(pixels(s)),
        };
        let path = std::path::Path::new(dir).join(format!("{s}.png"));
        std::fs::write(&path, picture).unwrap();
        println!("{}", path.display());
    }
}
