use manga_core::{Operation, Patch, Project};
use std::{fs, path::Path};
fn main() {
    let root = std::env::args().nth(1).expect("output directory");
    let mut db = Project::create(Path::new(&root), "顺序翻页测试".into()).unwrap();
    let mut pages = Project::open(Path::new("sample"), false)
        .unwrap()
        .snapshot(None)
        .unwrap()
        .book
        .pages;
    let mut count = 0u32;
    for p in &mut pages {
        for f in p.panels.iter_mut().chain(p.full.iter_mut()) {
            if f.image.is_none() {
                continue;
            }
            count += 1;
            let name = format!("panel-{count:04}.png");
            let mut state = count;
            let mut img = image::RgbImage::new(640, 864);
            for (x, y, pixel) in img.enumerate_pixels_mut() {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                let grain = (state >> 27) as u8;
                let band = (((x + 2 * y + count * 5) / 80) % 2) as u8;
                *pixel = image::Rgb([
                    ((x + count) % 180) as u8 + grain,
                    92 + grain + 60 * band,
                    (y % 200) as u8 + grain,
                ]);
            }
            img.save(Path::new(&root).join("assets").join(&name))
                .unwrap();
            f.image = Some(name);
            f.crop = None;
            f.candidates.clear();
        }
    }
    let operations = pages
        .into_iter()
        .map(|page| Operation::InsertPage { before: None, page })
        .collect();
    db.apply(
        Patch {
            base_revision: 1,
            message: "unique image workload".into(),
            operations,
        },
        false,
    )
    .unwrap();
    let bytes: u64 = fs::read_dir(Path::new(&root).join("assets"))
        .unwrap()
        .map(|p| p.unwrap().metadata().unwrap().len())
        .sum();
    println!("{count} assets, {} MiB", bytes / 1048576);
}
