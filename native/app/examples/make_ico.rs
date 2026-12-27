//! Writes app/icons/routedock.ico (the exe files' icon) and RouteDock.exe's further ones (desktop shortcuts, RouteDock's
//! files) from the drawing in `routedock::icon`, and into ui/web/icons the pictures the web app is installed with.
//!     cargo run -p routedock --example make_ico

fn main() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("icons");
    std::fs::create_dir_all(&dir).unwrap();
    let further = routedock_core::progicon::ICONS.map(|(_, look)| (look, look));
    for (name, look) in [("routedock", "ok")].into_iter().chain(further) {
        let path = dir.join(format!("{name}.ico"));
        std::fs::write(&path, routedock::icon::ico(routedock::icon::SIZES, look)).unwrap();
        println!("{}", path.display());
    }
    let web = dir.join("../../ui/web/icons");
    std::fs::create_dir_all(&web).unwrap();
    use routedock::icon::{png, png_full};
    // (Android shows a circle of 80 % at least; an iPhone only rounds the corners)
    let pictures = [
        ("icon-192", png(192)),
        ("icon-512", png(512)),
        ("maskable-512", png_full(512, 0.8)),
        ("apple-180", png_full(180, 0.9)),
    ];
    for (name, picture) in pictures {
        std::fs::write(web.join(format!("{name}.png")), picture).unwrap();
    }
}
