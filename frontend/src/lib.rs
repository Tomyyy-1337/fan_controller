#![allow(non_snake_case)]

use fan_controller_api::app_protocol::{BackgroundServiceMessage, FanControlRule, FrontendMessage};
use fan_controller_api::shared::{Fan, LED, LEDControlRule, RPM, StatusUpdateResponse};
use nsh_base::{ColumnVisibility, button, split_view, tab, tabs};
use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes};

use nsh_core::element::desktop::{current_window, window as app_window};
use nsh_core::geometry::Axis;
use nsh_core::prelude::*;
use nsh_base::terminal::is_terminal;
use nsh_base::theme;

mod background_link;
mod icons;
mod pages;
use background_link::LinkEvent;
use icons::light_bulb::light_bulb;
use pages::about::*;
use pages::led_control::led_control;

#[native_module("fan_controller/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    LedControl,
    About,
}

// Entry point for the App
#[component]
pub fn App() -> impl IntoElement {
    let section = signal(Page::LedControl);
    let visibility = signal(ColumnVisibility::Automatic);
    
    let led_rules: [Signal<LEDControlRule>; 2] = std::array::from_fn(|i| signal(LEDControlRule::Off));

    let fan_rules: [Signal<FanControlRule>; 8] = std::array::from_fn(|i| signal(FanControlRule::Fixed(50)));

    let fan_rpms = signal([RPM::new(0); 8]);

    let controller_status: Signal<Option<StatusUpdateResponse>> = signal(None);
    let connected = signal(false);

    let (commands, mut events) = background_link::start();

    // for (index, rule) in led_rules.into_iter().enumerate() {
    //     let commands = commands.clone();
    //     effect(move || {
    //         let _ = commands.send(led_command(index, rule.get()));
    //     });
    // }
    // for (index, rule) in fan_rules.into_iter().enumerate() {
    //     let commands = commands.clone();
    //     effect(move || {
    //         let _ = commands.send(fan_command(index, rule.get()));
    //     });
    // }

    // Applies events from the background service. Connecting (or reconnecting)
    // re-sends the current rules, so the service always matches the GUI.
    spawn(async move {
        while let Some(event) = events.recv().await {
            match event {
                LinkEvent::Connected => {
                    connected.set(true);
                }
                LinkEvent::Disconnected => {
                    connected.set(false);
                    controller_status.set(None);
                }
                LinkEvent::Message(BackgroundServiceMessage::CurrentSettings { fan_rules: new_fan_rules, led_rules: new_led_rules }) => {
                    for (i, rule) in new_fan_rules.iter().enumerate() {
                        fan_rules[i].set(*rule);
                    }
                    for (i, rule) in new_led_rules.iter().enumerate() {
                        led_rules[i].set(*rule);
                    }
                }
                LinkEvent::Message(BackgroundServiceMessage::ControllerStatusUpdate(status)) => {
                    controller_status.set(Some(status))
                }
                LinkEvent::Message(BackgroundServiceMessage::FanRPMUpdate(rpm)) => {
                    fan_rpms.set(rpm);
                }
                LinkEvent::Message(_) => {}
            }
        }
    });

    let content = move || {
        // Only the shown page is mounted; switching makes the other one anew.
        // In the terminal the detail is sized by its content unless pinned
        // to the panel's room, which is what lets its scroll overflow.
        let main_content = view()
            .flex_1()
            .min_h(px(0.0))
            .when(is_terminal(), |v| v.absolute().inset_0())
            .child(when(move || section.get() == Page::About, move || about()))
            .child(when(move || section.get() == Page::LedControl, move || led_control(led_rules)));

        view()
            .flex_1()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            .child(window_title_bar(connected))
            .child(
                split_view()
                    .flex_1()
                    .column_visibility(move || Some(visibility.get()))
                    .on_column_visibility_change(move |next: &ColumnVisibility| {
                        visibility.set(*next)
                    })
                    .sidebar(sidebar(section, visibility))
                    .detail(main_content),
            )
            .child(settings_button(visibility))
    };

    app_window()
        .id("main")
        .title("Fan Controller")
        .attributes(window_attributes())
        .content(content)
}

// The command that sets the rule of the LED at `index` (0 or 1).
fn led_command(index: usize, rule: LEDControlRule) -> FrontendMessage {
    let led = if index == 0 { LED::LED0 } else { LED::LED1 };
    FrontendMessage::SetLEDRule { led, rule }
}

// The command that sets the rule of the fan at `index` (0 to 7).
fn fan_command(index: usize, rule: FanControlRule) -> FrontendMessage {
    const FANS: [Fan; 8] = [Fan::Fan0, Fan::Fan1, Fan::Fan2, Fan::Fan3, Fan::Fan4, Fan::Fan5, Fan::Fan6, Fan::Fan7];
    FrontendMessage::SetFanControlRule { fan: FANS[index], rule }
}

// The window's top bar with the app title and the light-mode toggle. It
// replaces the system title bar hidden by `window_attributes`.
fn window_title_bar(connected: Signal<bool>) -> impl IntoElement {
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
                .child(light_bulb()),
        );

    let window = current_window();
    let area = computed(move || window.title_bar());
    view()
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
        .child(
            view()
                .size(px(10.0))
                .rounded_full()
                .mr_2()
                .bg(move || {
                    if connected.get() {
                        Hsla::from(nsh_core::Color(0x22c55eff))
                    } else {
                        Hsla::from(nsh_core::Color(0xef4444ff))
                    }
                }),
        )
        .when(!is_terminal(), |bar| bar.child(mode_toggle))
}

// Hides the system title bar so the app's `top_bar` replaces it.
fn window_attributes() -> WindowAttributes {
    let mut title_bar = TitleBarOptions::default();
    title_bar.style = TitleBarStyle::Hidden;
    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(title_bar);
    attributes
}

// Toggles the sidebar. Hidden while the sidebar is shown.
fn settings_button(visibility: Signal<ColumnVisibility>) -> impl IntoElement {
    let sidebar_shown = move || !matches!(visibility.get(), ColumnVisibility::DetailOnly);

    button()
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
        )
}

// The sidebar with the page tabs and a Close button that hides it.
fn sidebar(section: Signal<Page>, visibility: Signal<ColumnVisibility>) -> impl IntoElement {
    // A tab's row in the sidebar. Where the room is compact, picking one
    // brings its detail in front of the list.
    let tabs_row = move |label: &'static str, target: Page| {
        let selected = move || section.get() == target;
        tab()
            .selected(selected)
            .on_press(move |_: &()| {
                section.set(target);
                if horizontal_size_class() == SizeClass::Compact {
                    visibility.set(ColumnVisibility::DetailOnly);
                }
            })
            .px_4()
            .py_3()
            .rounded(px(8.0))
            .border_1()
            .border_color(move || if selected() { theme().border } else { AdaptiveColor::TRANSPARENT })
            .bg(move || if selected() { theme().sidebar_accent } else { theme().color("sidebar-tab").unwrap_or(theme().sidebar) })
            .hover(move |s| {
                s.bg(move || if selected() { theme().sidebar_accent } else { theme().color("sidebar-tab-hover").unwrap_or(theme().sidebar) })
                    .border_color(move || theme().border)
            })
            .active(|s| s.scale(0.98))
            .child(text(label).text_color(move || theme().sidebar_foreground))
    };

    let close_button = button()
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

    view()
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
                .flex_col()
                .gap_1()
                .child(tabs_row("LED controll", Page::LedControl))
                .child(tabs_row("About", Page::About)),
        )
        .child(close_button)
}
