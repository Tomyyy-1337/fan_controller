use nsh_base::theme;
use nsh_core::prelude::*;

// The light bulb icon, shown in the mode toggle.
pub(crate) fn light_bulb() -> impl IntoElement {
    view()
        .size(px(24.0))
        .items_center()
        .justify_center()
        .child(ray(11.0, 0.0, 2.0, 3.0))
        .child(ray(1.0, 9.0, 3.0, 2.0))
        .child(ray(20.0, 9.0, 3.0, 2.0))
        .child(ray(4.0, 2.0, 2.0, 2.0))
        .child(ray(18.0, 2.0, 2.0, 2.0))
        .child(
            view()
                .flex_col()
                .items_center()
                .child(
                    view()
                        .size(px(12.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(move || theme().sidebar_foreground),
                )
                .child(
                    view()
                        .w(px(6.0))
                        .h(px(4.0))
                        .bg(move || theme().sidebar_foreground),
                ),
        )
}

// A light bulb's ray, shown while the app is in light mode.
fn ray(x: f32, y: f32, w: f32, h: f32) -> impl IntoElement {
    view()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .rounded(px(1.0))
        .bg(move || theme().sidebar_foreground)
        .style_when(move || dark(), |s| s.hidden())
}
