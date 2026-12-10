#![allow(non_snake_case)]

use nsh_base::plot::{Curve, Scale, area, grid, line, plot};
use nsh_base::{ColumnVisibility, button, split_view, tab, tabs};
use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes};
use nsh_core::element::{RowAccessor, Rows, StyleRefinement};

use nsh_core::element::desktop::{current_window, window as app_window};
use nsh_core::geometry::{Axis, DefiniteLength, Percentage};
use nsh_core::prelude::*;
use nsh_base::theme;
use std::cell::Cell;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SAMPLE_COUNT: usize = 100;

#[native_module("fan_controller/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[derive(Clone, Copy, PartialEq)]
enum Section {
    Counter,
    About,
    Graph,
}

// Entry point for the App
#[component]
pub fn App() -> impl IntoElement {
    let section = signal(Section::Counter);
    let visibility = signal(ColumnVisibility::Automatic);
    let count = signal(0_u32);

    // Samples are taken whatever page is shown, so the graphs have history
    // when they are opened.
    let series: [Series; GRAPH_COUNT] = std::array::from_fn(|_| Series {
        samples: signal(Vec::<f32>::new()),
        hovered: signal(None::<u32>),
    });
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    
    let rng = Cell::new(seed);
    set_interval(Duration::from_secs(1), move || {
        for graph in series {
            let mut s = rng.get();
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            rng.set(s);
            let noise = (s >> 40) as f32 / (1_u64 << 24) as f32 * 2.0 - 1.0;
            graph.samples.update(|v| {
                // Temperature-like: drift from the last reading, with a slight pull toward the middle.
                let prev = v.last().copied().unwrap_or(0.5);
                let next = (prev + (0.5 - prev) * 0.05 + noise * 0.03).clamp(0.0, 1.0);
                v.push(next);
                if v.len() > SAMPLE_COUNT {
                    v.remove(0);
                }
            });
        }
    });
    let compact = move || horizontal_size_class() == SizeClass::Compact;

    // A tab's row in the sidebar. Where the room is compact, picking one
    // brings its detail in front of the list.
    let row = move |label: &'static str, target: Section| {
        let selected = move || section.get() == target;
        tab()
            .selected(selected)
            .on_press(move |_: &()| {
                section.set(target);
                if compact() {
                    visibility.set(ColumnVisibility::DetailOnly);
                }
            })
            .px_4()
            .py_3()
            .rounded(px(8.0))
            .border_1()
            .border_color(move || if selected() { theme().border } else { AdaptiveColor::TRANSPARENT })
            .bg(move || if selected() { theme().sidebar_accent } else { tab_color("sidebar-tab") })
            .hover(move |s| {
                s.bg(move || if selected() { theme().sidebar_accent } else { tab_color("sidebar-tab-hover") })
                    .border_color(move || theme().border)
            })
            .active(|s| s.scale(0.98))
            .child(text(label).text_color(move || theme().sidebar_foreground))
    };

    let content = move || {
        let close = button()
            .px_4()
            .py_2()
            .rounded(px(8.0))
            .bg(move || theme().muted)
            .border_1()
            .border_color(move || theme().border)
            .active(|s| s.scale(0.98))
            .hover(|s| s.bg(move || theme().color("muted-hover").unwrap_or(theme().muted)))
            .on_press(move || visibility.set(ColumnVisibility::DetailOnly))
            .child(text("Close").text_color(move || theme().muted_foreground));

        let sidebar = view()
            .flex_1()
            .p_2()
            .gap_2()
            .bg(move || theme().sidebar)
            .text_color(move || theme().sidebar_foreground)
            .border_r_1()
            .border_color(move || theme().border)
            .child(
                tabs()
                    .flex_1()
                    .orientation(Axis::Vertical)
                    .gap_1()
                    .child(row("Counter", Section::Counter))
                    .child(row("About", Section::About))
                    .child(row("Graph", Section::Graph)),
            )
            .child(close);

        // Only the shown page is mounted; switching makes the other one anew.
        let detail = view()
            .flex_1()
            .p_safe_area()
            .gap_2()
            .child(
                view().flex_1().child(
                    when(move || section.get() == Section::Counter, move || counter(count))
                        .otherwise(move || {
                            when(move || section.get() == Section::About, move || about())
                                .otherwise(move || {
                                    when(move || section.get() == Section::Graph, move || graph_page(series))
                                })
                        }),
                ),
            );

        let sidebar_shown = move || !matches!(visibility.get(), ColumnVisibility::DetailOnly);

        let settings = button()
            .accessibility_label("Menu")
            .accessibility_hint("Shows or hides the sidebar")
            .absolute()
            .left(px(12.0))
            .bottom(px(12.0))
            .z_index(1)
            .size(px(40.0))
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .bg(move || theme().background)
            .border_1()
            .border_color(move || theme().sidebar_border)
            .hover(|s| s.bg(move || theme().sidebar))
            .active(|s| s.scale(0.98))
            .style_when(move || sidebar_shown(), |s| s.hidden())
            .on_press(move || {
                visibility.set(if sidebar_shown() {
                    ColumnVisibility::DetailOnly
                } else {
                    ColumnVisibility::All
                })
            })
            .child(
                view()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(text("☰").text_size(px(18.0)).text_color(move || theme().sidebar_foreground)),
            );

        let mode_toggle = button()
            .accessibility_label("Toggle light mode")
            .h(px(24.0))
            .px_2()
            .mr_2()
            .rounded(px(6.0))
            .items_center()
            .justify_center()
            .hover(|s| s.bg(move || theme().accent))
            .active(|s| s.scale(0.98))
            .on_press(move || {
                let next = if dark() { Appearance::Light } else { Appearance::Dark };
                set_color_scheme(next);
            })
            .child(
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
                    ),
            );

        // Replaces the system title bar hidden by `window_attributes`. Its
        // side insets follow the window's title bar area directly, so the
        // content moves with the window during a resize, not after it.
        let window = current_window();
        let area = computed(move || window.title_bar());
        let bar = view()
            .flex_row()
            .items_center()
            .flex_shrink(0.0)
            .min_h(move || Length::from(area.get().top))
            .pl(move || Length::from(area.get().left))
            .pr(move || Length::from(area.get().right))
            .window_drag(true)
            .bg(move || theme().sidebar)
            .border_b_1()
            .border_color(move || theme().border)
            .child(
                view()
                    .flex_1()
                    .h(px(32.0))
                    .flex_row()
                    .items_center()
                    .px_3()
                    .child(
                        text("Fan Controller")
                            .text_size(px(13.0))
                            .text_color(move || theme().sidebar_foreground),
                    ),
            )
            .child(mode_toggle);

        view()
            .flex_1()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            .child(bar)
            .child(
                split_view()
                    .flex_1()
                    .column_visibility(move || Some(visibility.get()))
                    .on_column_visibility_change(move |next: &ColumnVisibility| {
                        visibility.set(*next)
                    })
                    .sidebar(sidebar)
                    .detail(detail),
            )
            .child(settings)
    };

    app_window()
        .id("main")
        .title("Fan Controller")
        .attributes(window_attributes())
        .content(content)
}

// Hides the system title bar so the app's `title_bar` above replaces it.
fn window_attributes() -> WindowAttributes {
    let mut title_bar = TitleBarOptions::default();
    title_bar.style = TitleBarStyle::Hidden;
    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(title_bar);
    attributes
}

pub(crate) const GRAPH_COUNT: usize = 4;

// Names of the graph data sources, shown as panel titles.
pub(crate) const SOURCE_NAMES: [&str; GRAPH_COUNT] = ["Random 1", "Random 2", "Random 3", "Random 4"];

// The signals behind one graph: its samples and the sample under the pointer.
#[derive(Clone, Copy)]
pub(crate) struct Series {
    samples: Signal<Vec<f32>>,
    hovered: Signal<Option<u32>>,
}

// Four graphs in a 2×2 grid.
fn graph_page(series: [Series; GRAPH_COUNT]) -> impl IntoElement {
    view()
        .flex_1()
        .p_4()
        .gap_3()
        .child(
            view()
                .flex_row()
                .flex_1()
                .gap_3()
                .child(graph(SOURCE_NAMES[0], series[0]))
                .child(graph(SOURCE_NAMES[1], series[1])),
        )
        .child(
            view()
                .flex_row()
                .flex_1()
                .gap_3()
                .child(graph(SOURCE_NAMES[2], series[2]))
                .child(graph(SOURCE_NAMES[3], series[3])),
        )
}

// A smooth line plot of the last `SAMPLE_COUNT` samples in [0, 1]. Each sample
// keeps its slot in the window as its x, so the line scrolls in from the right.
// The header shows the newest value; hovering marks the sample under the pointer.
pub(crate) fn graph(title: &'static str, series: Series) -> impl IntoElement {
    let Series { samples, hovered } = series;
    let newest = move || {
        let values = samples.get();
        let value = hovered
            .get()
            .and_then(|index| values.get(index as usize).copied())
            .or_else(|| values.last().copied());
        format!("{:.2}", value.unwrap_or_default())
    };
    // Hovered sample's x as a fraction of the plot width.
    let hover_fraction = move || {
        let len = samples.get().len();
        hovered
            .get()
            .map(|index| ((SAMPLE_COUNT - len) as f32 + index as f32) / (SAMPLE_COUNT - 1) as f32)
            .unwrap_or(0.0)
    };
    // Seconds before the newest sample, shown under the hovered point.
    let hover_time = move || {
        let len = samples.get().len();
        hovered
            .get()
            .map(|index| {
                let ago = len.saturating_sub(1 + index as usize);
                if ago == 0 { "now".to_string() } else { format!("-{ago}s") }
            })
            .unwrap_or_default()
    };
    view()
        .flex_1()
        .p_3()
        .gap_2()
        .child(
            view()
                .flex_row()
                .justify_between()
                .items_center()
                .child(
                    view()
                        .gap_1()
                        .child(text(title).text_size(px(18.0)).text_color(move || theme().foreground))
                        .child(text("1 Hz · 100 samples").text_color(move || theme().muted_foreground).text_size(px(12.0))),
                )
                .child(text(newest).text_size(px(26.0)).text_color(move || theme().foreground)),
        )
        .child(
            view()
                .flex_1()
                .w_full()
                .rounded(px(12.0))
                .overflow_hidden()
                .border_1()
                .border_color(move || theme().border)
                .child(
                    view()
                        .flex_1()
                        .flex_row()
                        .child(
                            view().flex_1().child(
                                plot()
                                    .data(move || sample_rows(&samples.get()))
                                    .x(RowAccessor::from("x"))
                                    .y(RowAccessor::from("y"))
                                    .x_scale(Scale::Linear {
                                        domain: Some([0.0, (SAMPLE_COUNT - 1) as f64]),
                                        reverse: false,
                                    })
                                    .y_scale(Scale::Linear {
                                        domain: Some([0.0, 1.0]),
                                        reverse: false,
                                    })
                                    .interactive(true)
                                    .stroke_width(px(3.0))
                                    .cross_line_style(|s: StyleRefinement| {
                                        s.w(px(1.0)).bg(theme().muted_foreground)
                                    })
                                    .dot_style(|s: StyleRefinement| {
                                        s.w(px(9.0)).h(px(9.0)).rounded_full().bg(theme().primary)
                                    })
                                    .w_full()
                                    .flex_1()
                                    .on_hover_change(move |index: &Option<u32>| hovered.set(*index))
                                    .child(
                                        grid()
                                            .y(vec![0.25, 0.5, 0.75])
                                            .stroke_width(px(1.0))
                                            .opacity(0.2),
                                    )
                                    .child(
                                        area()
                                            .y1(RowAccessor::from("y"))
                                            .curve(Curve::Natural)
                                            .opacity(0.15),
                                    )
                                    .child(line().curve(Curve::Natural)),
                            ),
                        )
                        .child(
                            view()
                                .w(px(40.0))
                                .flex_col()
                                .justify_between()
                                .py_1()
                                .children(["1.00", "0.75", "0.50", "0.25", "0.00"].map(|label| {
                                    text(label)
                                        .text_size(px(11.0))
                                        .text_color(move || theme().muted_foreground)
                                })),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .child(
                            view()
                                .flex_1()
                                .flex_row()
                                .justify_between()
                                .px_3()
                                .pb_4()
                                .children(["-99s", "-75s", "-50s", "-25s", "now"].map(|label| {
                                    text(label)
                                        .text_size(px(11.0))
                                        .text_color(move || theme().muted_foreground)
                                }))
                                .child(
                                    view()
                                        .absolute()
                                        .top(px(0.0))
                                        .z_index(10)
                                        .left(move || DefiniteLength::Fraction(Percentage(hover_fraction())))
                                        .translate_x(DefiniteLength::Fraction(Percentage(-0.5)))
                                        .w(px(56.0))
                                        .flex_row()
                                        .justify_center()
                                        .px_2()
                                        .py_1()
                                        .rounded(px(6.0))
                                        .bg(move || {
                                            if hovered.get().is_some() {
                                                theme().muted
                                            } else {
                                                AdaptiveColor::TRANSPARENT
                                            }
                                        })
                                        .child(
                                            text(hover_time)
                                                .text_size(px(11.0))
                                                .text_color(move || theme().foreground),
                                        ),
                                ),
                        )
                        .child(view().w(px(40.0))),
                ),
        )
}

fn sample_rows(samples: &[f32]) -> Rows {
    let first = SAMPLE_COUNT - samples.len();
    let xs = (0..samples.len()).map(|i| (first + i) as f64).collect();
    let ys = samples.iter().map(|&v| v as f64).collect();
    Rows::from_columns(samples.len(), [("x".into(), xs), ("y".into(), ys)])
}


fn tab_color(name: &str) -> AdaptiveColor {
    theme().color(name).unwrap_or(theme().sidebar)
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

// Counter component example. The count is owned by `App`, so it survives the
// page being unmounted.
fn counter(count: Signal<u32>) -> impl IntoElement {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_4()
        .child(
            text(move || format!("Count: {}", count.get())).text_size(px(28.0)),
        )
        .child(
            view()
                .px_5()
                .py_3()
                .rounded(px(10.0))
                .bg(move || theme().primary)
                .hover(|s| {
                    s.bg(move || theme().color("primary-hover").unwrap_or(theme().primary))
                })
                .active(|s| s.scale(0.98))
                .on_press(move || count.update(|value| *value += 1))
                .child(
                    text("Tap").text_size(px(17.0)).text_color(move || {
                        theme().primary_foreground
                    }),
                ),
        )
}