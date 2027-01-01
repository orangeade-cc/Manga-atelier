#![windows_subsystem = "windows"]
use atelier_native_lab::{
    Frame, RgbaImage, Source,
    bench::{Bench, args},
    scene::*,
};
use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, RenderImage,
    Window, WindowBounds, WindowOptions, div, img, prelude::*, px, rgb, size,
};
use gpui_platform::application;
use std::sync::Arc;
struct Viewer {
    source: Source,
    v: View,
    cache: Cache<Arc<RenderImage>>,
    bench: Bench,
    focus: FocusHandle,
}
fn image(mut im: RgbaImage) -> Arc<RenderImage> {
    for p in im.pixels_mut() {
        p.0.swap(0, 2)
    }
    Arc::new(RenderImage::new(vec![Frame::new(im)]))
}
impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        self.bench
            .advance(&mut self.v, &mut self.source, w, h, window.scale_factor());
        if self.bench.done {
            cx.quit()
        }
        self.v.layout(&self.source, w, h, "GPUI");
        self.cache.prepare(&self.source, &mut self.v, image, |old| {
            let _ = window.drop_image(old);
        });
        if self.bench.active() {
            cx.on_next_frame(window, |_, _, cx| cx.notify())
        }
        #[cfg(feature = "snapshot")]
        if let Ok(path) = std::env::var("ATELIER_LAB_SNAPSHOT") {
            cx.on_next_frame(window, move |_, win, cx| {
                win.render_to_image().unwrap().save(path).unwrap();
                cx.quit()
            });
        }
        let mut root = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family("Microsoft YaHei UI")
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|me, e: &MouseDownEvent, _, cx| {
                    if !me.bench.active() {
                        let (x, y) = (e.position.x.into(), e.position.y.into());
                        me.v.begin(&me.source, x, y);
                        if !me.v.held() {
                            me.v.click(x, y, me.source.book.pages.len())
                        }
                        cx.notify()
                    }
                }),
            )
            .on_mouse_move(cx.listener(|me, e: &gpui::MouseMoveEvent, _, cx| {
                if me.v.held() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        me.v.move_to(&mut me.source, e.position.x.into(), e.position.y.into());
                        cx.notify()
                    } else {
                        me.v.release()
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|me, e: &gpui::MouseUpEvent, _, cx| {
                    if me.v.held() {
                        me.v.move_to(&mut me.source, e.position.x.into(), e.position.y.into());
                        me.v.release();
                        cx.notify()
                    }
                }),
            )
            .on_key_down(cx.listener(|me, e: &KeyDownEvent, _, cx| {
                if me.bench.active() {
                    return;
                }
                let a = match e.keystroke.key.as_str() {
                    "left" => Action::Move(-1),
                    "right" => Action::Move(1),
                    "up" => Action::Zoom(1.15),
                    "down" => Action::Zoom(1. / 1.15),
                    "enter" => Action::Grid,
                    _ => return,
                };
                me.v.apply(a, me.source.book.pages.len());
                cx.notify();
            }));
        for op in &self.v.ops {
            root = match op {
                Op::Rect(Box2(x, y, w, h), color, rad) => root.child(
                    div()
                        .absolute()
                        .left(px(*x))
                        .top(px(*y))
                        .w(px(*w))
                        .h(px(*h))
                        .rounded(px(*rad))
                        .bg(rgb(*color)),
                ),
                Op::Text(x, y, s, c, t) => root.child(
                    div()
                        .absolute()
                        .left(px(*x))
                        .top(px(*y))
                        .text_size(px(*s))
                        .line_height(px(*s + 4.))
                        .text_color(rgb(*c))
                        .whitespace_nowrap()
                        .child(t.clone()),
                ),
                Op::Pic(i, small, b, c) => root.child(
                    div()
                        .absolute()
                        .left(px(c.0))
                        .top(px(c.1))
                        .w(px(c.2))
                        .h(px(c.3))
                        .overflow_hidden()
                        .child(
                            img(self.cache.map[&(*i, *small)].clone())
                                .absolute()
                                .left(px(b.0 - c.0))
                                .top(px(b.1 - c.1))
                                .w(px(b.2))
                                .h(px(b.3)),
                        ),
                ),
            };
        }
        root
    }
}
fn main() {
    let (path, bench) = args();
    let source = Source::open(&path);
    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1200.), px(760.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |win, cx| {
                win.set_window_title("Manga Atelier  /  GPUI");
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    focus.focus(win, cx);
                    Viewer {
                        source,
                        bench,
                        focus,
                        v: View::default(),
                        cache: Cache::default(),
                    }
                })
            },
        )
        .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        cx.activate(true);
    })
}
