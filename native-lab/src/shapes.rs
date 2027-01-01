use crate::ink;
use manga_core::Shape;
use tiny_skia::{Color, FillRule, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};
pub fn outline(shape: &Shape, r: Rect) -> Path {
    use Shape::*;
    if matches!(shape, Box | Caption) {
        return PathBuilder::from_rect(r);
    }
    if matches!(shape, Oval | EllipseMind | Strokes | DoubleStrokes | Text) {
        return PathBuilder::from_oval(r).unwrap();
    }
    let mut path = PathBuilder::new();
    let n = match shape {
        Polygon => 8,
        Shout => 30,
        Harsh => 48,
        Concentration => 104,
        _ => 180,
    };
    for j in 0..n {
        let theta = std::f32::consts::TAU * j as f32 / n as f32;
        let (y, x) = theta.sin_cos();
        let power = match shape {
            Rounded => 0.39,
            Soft => 0.76,
            _ => 1.,
        };
        let rad = match shape {
            Shout | Harsh | Concentration if j % 2 == 1 => 0.83,
            Harsh => 1. - 0.08 * (theta * 7.).sin().abs(),
            Thought => 0.95 + 0.05 * (theta * 11.).cos(),
            _ => 1.,
        };
        let dx = r.x() + r.width() * 0.5 * (1. + rad * x.signum() * x.abs().powf(power));
        let dy = r.y() + r.height() * 0.5 * (1. + rad * y.signum() * y.abs().powf(power));
        if j == 0 {
            path.move_to(dx, dy)
        } else {
            path.line_to(dx, dy)
        }
    }
    path.close();
    path.finish().unwrap_or_else(|| PathBuilder::from_rect(r))
}
pub fn previews() -> Vec<(Shape, Pixmap)> {
    use Shape::*;
    [
        Soft,
        Oval,
        Rounded,
        Caption,
        Shout,
        Harsh,
        Thought,
        EllipseMind,
        Polygon,
        Concentration,
        Strokes,
        DoubleStrokes,
    ]
    .into_iter()
    .map(|shape| {
        let mut img = Pixmap::new(76, 52).unwrap();
        img.fill(Color::WHITE);
        let body = outline(&shape, Rect::from_xywh(7., 5., 61., 38.).unwrap());
        let stroke = Stroke {
            width: if matches!(shape, Strokes) { 3.8 } else { 2. },
            ..Default::default()
        };
        let pen = ink(Color::BLACK);
        if matches!(shape, Oval | Soft | Rounded | Shout | Harsh | Polygon) {
            let mut p = PathBuilder::new();
            p.move_to(45., 32.);
            p.line_to(63., 51.);
            p.line_to(54., 32.);
            let tail = p.finish().unwrap();
            img.stroke_path(&tail, &pen, &stroke, Transform::identity(), None);
            img.fill_path(
                &body,
                &ink(Color::WHITE),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        img.stroke_path(&body, &pen, &stroke, Transform::identity(), None);
        if matches!(shape, DoubleStrokes) {
            img.stroke_path(
                &body,
                &pen,
                &stroke,
                Transform::from_row(0.87, 0., 0., 0.85, 5., 3.),
                None,
            )
        }
        if matches!(shape, EllipseMind | Thought) {
            img.fill_path(
                &PathBuilder::from_circle(59., 45., 3.).unwrap(),
                &pen,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        (shape, img)
    })
    .collect()
}
