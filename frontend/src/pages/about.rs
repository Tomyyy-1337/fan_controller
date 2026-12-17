use nsh_core::prelude::*;

// About tab
#[component]
pub fn About() -> impl IntoElement {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_2()
        .child(text("Fan Controller").text_size(px(22.0)))
        .child(text(format!("Version {}", env!("CARGO_PKG_VERSION"))))
}
