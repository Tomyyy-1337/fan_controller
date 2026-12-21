use fan_controller_api::shared::{Brightness, Color, LEDControlRule};
use nsh_base::terminal::is_terminal;
use nsh_base::{
    ColorChannel, ColorPickerEvent, ColorSpace, SelectEntry, SelectItem, SliderValue,
    color_field, color_picker, color_slider, color_swatch, select, slider, tab, tabs, theme,
};
use nsh_core::element::SharedString;
use nsh_core::prelude::*;

// LED control tab.
pub(crate) fn led_control(led_rules: [Signal<LEDControlRule>; 2]) -> impl IntoElement {
    let selected_led = signal(1usize);

    scroll().flex_1().min_h(px(0.0)).overflow_hidden().child(
        view()
            .p_4()
            .gap_4()
            .child(
                view()
                    .gap_1()
                    .child(
                        text("LED control")
                            .text_size(px(24.0))
                            .font_weight(FontWeight::BOLD),
                    )
                    .child(view().h(px(1.0)).bg(move || theme().border)),
            )
            .child(
                tabs()
                    .flex_row()
                    .gap_3()
                    .child(led_button(selected_led, 1))
                    .child(led_button(selected_led, 2)),
            )
            .child(when(
                move || selected_led.get() == 1,
                move || led_settings(1, led_rules[0].clone()),
            ))
            .child(when(
                move || selected_led.get() == 2,
                move || led_settings(2, led_rules[1].clone()),
            )),
    )
}

// Settings for the currently selected LED.
fn led_settings(led: usize, led_rule: Signal<LEDControlRule>) -> impl IntoElement {
    view()
        .gap_4()
        .child(
            text(move || format!("LED {} settings", led))
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .gap_2()
                .child(
                    text("Rule")
                        .text_size(px(13.0))
                        .text_color(move || theme().muted_foreground),
                )
                .child(rule_select(led_rule)),
        )
        .child(when(
            move || matches!(led_rule.get(), LEDControlRule::Static { .. }),
            move || static_color_picker(led_rule),
        ))
        .child(when(
            move || matches!(led_rule.get(), LEDControlRule::Rainbow { .. }),
            move || rainbow_frequency_slider(led_rule),
        ))
}

// Update frequency range in Hz; the firmware gets the period in ms (1000 / Hz).
const MIN_HZ: u32 = 1;
const MAX_HZ: u32 = 100;

// Edits how often a Rainbow rule's colors are refreshed.
fn rainbow_frequency_slider(led_rule: Signal<LEDControlRule>) -> impl IntoElement {
    view()
        .gap_2()
        .child(
            view()
                .flex_row()
                .justify_between()
                .w(px(240.0))
                .child(
                    text("Update frequency")
                        .text_size(px(13.0))
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    text(move || format!("{} Hz", rainbow_frequency_hz(led_rule.get())))
                        .text_size(px(13.0))
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            slider()
                .min(MIN_HZ as f64)
                .max(MAX_HZ as f64)
                .step(1.0)
                .value(move || {
                    Some(SliderValue::from(rainbow_frequency_hz(led_rule.get()) as f64))
                })
                .on_change(move |value: &SliderValue| {
                    let hz = (value.start().round() as u32).clamp(MIN_HZ, MAX_HZ);
                    led_rule.update(|rule| {
                        if let LEDControlRule::Rainbow {
                            update_frequency_ms,
                            ..
                        } = rule
                        {
                            *update_frequency_ms = (1000 / hz) as u16;
                        }
                    });
                })
                .accessibility_label("Update frequency")
                .track_class("h-[10px] rounded-full")
                .track_style(|s| s.rounded_full())
                .indicator_class("h-[10px] rounded-full")
                .indicator_style(|s| s.bg(move || theme().muted).rounded_full())
                .range_style(|s| s.bg(move || theme().accent).rounded_full())
                .thumb_style(|s| {
                    s.size(px(18.0))
                        .rounded_full()
                        .bg(move || theme().accent)
                        .border_2()
                        .border_color(move || theme().background)
                })
                .w(px(240.0))
                .h(px(24.0)),
        )
}

// The update frequency of a Rainbow rule in Hz, derived from its period in ms.
fn rainbow_frequency_hz(rule: LEDControlRule) -> u32 {
    match rule {
        LEDControlRule::Rainbow {
            update_frequency_ms,
            ..
        } => (1000 / update_frequency_ms.max(1) as u32).clamp(MIN_HZ, MAX_HZ),
        _ => 20,
    }
}

// Preset colors offered as swatches under the picker.
const PRESETS: [u32; 8] = [
    0xef4444ff, 0xf97316ff, 0xeab308ff, 0x22c55eff, 0x06b6d4ff, 0x3b82f6ff, 0x8b5cf6ff, 0xec4899ff,
];

// Edits the color of a Static rule.
fn static_color_picker(led_rule: Signal<LEDControlRule>) -> impl IntoElement {
    let initial = to_hsla(static_color(led_rule.get()));

    let mut swatches = view().flex_row().gap_2();
    for preset in PRESETS {
        swatches = swatches.child(
            color_swatch()
                .color(Hsla::from(nsh_core::Color(preset)))
                .size(px(24.0))
                .rounded_full()
                .border_2()
                .border_color(white()),
        );
    }

    view()
        .gap_2()
        .child(
            text("Color")
                .text_size(px(13.0))
                .text_color(move || theme().muted_foreground),
        )
        .child(
            view()
                .gap_3()
                .p_3()
                .w(px(266.0))
                .rounded_lg()
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().background)
                .child(
                    color_picker()
                        .default_value(initial)
                        // Applies the color once the drag ends; `Change` fires on every drag tick.
                        .on_change(move |e: &ColorPickerEvent| {
                            if let ColorPickerEvent::ChangeEnd(value, _) = e {
                                let new_color = to_color(*value);
                                led_rule.update(|rule| {
                                    if let LEDControlRule::Static { color, .. } = rule {
                                        *color = new_color;
                                    }
                                });
                            }
                        })
                        .child(
                            view()
                                .gap_3()
                                .w(px(240.0))
                                .child(channel_row("H", ColorChannel::Hue))
                                .child(channel_row("S", ColorChannel::Saturation))
                                .child(channel_row("B", ColorChannel::Brightness))
                                .child(
                                    color_field()
                                        .placeholder("Hex")
                                        .accessibility_label("Hex color")
                                        .w(px(240.0))
                                        .h(px(28.0)),
                                )
                                .child(swatches),
                        ),
                ),
        )
}

// One HSB channel: a letter, its slider, and its number.
fn channel_row(letter: &'static str, channel: ColorChannel) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .w(px(240.0))
        .child(
            text(letter)
                .w(px(14.0))
                .text_size(px(13.0))
                .text_color(move || theme().muted_foreground),
        )
        .child(
            color_slider()
                .color_space(ColorSpace::Hsb)
                .channel(channel)
                .accessibility_label(letter)
                .track_class("h-[10px] rounded-full")
                .track_style(|s| s.rounded_full())
                .thumb_style(|s| {
                    s.size(px(16.0))
                        .rounded_full()
                        .border_2()
                        .border_color(white())
                })
                .fill_thumb(true)
                .flex_1()
                .h(px(18.0)),
        )
        .child(
            color_field()
                .color_space(ColorSpace::Hsb)
                .channel(channel)
                .accessibility_label(letter)
                .w(px(64.0))
                .h(px(28.0)),
        )
}

fn static_color(rule: LEDControlRule) -> Color {
    match rule {
        LEDControlRule::Static { color, .. } => color,
        _ => Color::rgb(255, 255, 255),
    }
}

// Converts our RGB color into the picker's color.
fn to_hsla(color: Color) -> Hsla {
    let packed = ((color.red as u32) << 24)
        | ((color.green as u32) << 16)
        | ((color.blue as u32) << 8)
        | 0xff;
    Hsla::from(nsh_core::Color(packed))
}

// Converts the picker's color into our RGB color.
fn to_color(hsla: Hsla) -> Color {
    let packed = nsh_core::Color::from(hsla).0;
    Color::rgb(
        (packed >> 24) as u8,
        (packed >> 16) as u8,
        (packed >> 8) as u8,
    )
}

// Picks the rule kind of an LED; switching to a kind applies its default settings.
fn rule_select(led_rule: Signal<LEDControlRule>) -> impl IntoElement {
    select()
        .items(vec![
            SelectItem::new("off", "Off"),
            SelectItem::new("static", "Static"),
            SelectItem::new("rainbow", "Rainbow"),
        ])
        .value(move || Some(SharedString::from(rule_kind(led_rule.get()))))
        .accessibility_label("LED rule")
        .popup_style(|s| {
            s.p(px(6.0))
                .rounded(px(12.0))
                .border_1()
                .bg(move || theme().background)
                .border_color(move || theme().border)
        })
        .render_item(move |e: &SelectEntry| {
            let kind = ITEM_KINDS[e.index as usize];
            let selected = move || rule_kind(led_rule.get()) == kind;
            view()
                .h(px(40.0))
                .px_3()
                .flex_row()
                .items_center()
                .rounded(px(8.0))
                .bg(move || {
                    if selected() {
                        theme().accent
                    } else {
                        theme().background
                    }
                })
                .when(!is_terminal(), |v| {
                    v.hover(move |s| {
                        s.bg(move || {
                            if selected() {
                                theme().accent
                            } else {
                                theme().muted
                            }
                        })
                    })
                })
                .child(
                    text(e.title.clone())
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || {
                            if selected() {
                                theme().accent_foreground
                            } else {
                                theme().foreground
                            }
                        }),
                )
        })
        .on_change(move |v: &Option<SharedString>| {
            if let Some(kind) = v {
                led_rule.set(default_rule(kind));
            }
        })
        .trigger(
            view()
                .w(px(240.0))
                .h(px(44.0))
                .px_4()
                .flex_row()
                .items_center()
                .justify_between()
                .rounded(px(12.0))
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().background)
                .when(!is_terminal(), |v| v.hover(|s| s.bg(move || theme().muted)))
                .child(
                    text(move || rule_label(led_rule.get()))
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text("▾")
                        .text_size(px(14.0))
                        .text_color(move || theme().muted_foreground),
                ),
        )
}

// The kinds offered by the rule dropdown, in the order of its items.
const ITEM_KINDS: [&str; 3] = ["off", "static", "rainbow"];

fn rule_kind(rule: LEDControlRule) -> &'static str {
    match rule {
        LEDControlRule::Off => "off",
        LEDControlRule::Static { .. } => "static",
        LEDControlRule::Rainbow { .. } => "rainbow",
    }
}

fn rule_label(rule: LEDControlRule) -> &'static str {
    match rule {
        LEDControlRule::Off => "Off",
        LEDControlRule::Static { .. } => "Static",
        LEDControlRule::Rainbow { .. } => "Rainbow",
    }
}

fn default_rule(kind: &str) -> LEDControlRule {
    match kind {
        "static" => LEDControlRule::Static {
            color: Color::rgb(255, 255, 255),
            brightness: Brightness::new(100),
        },
        "rainbow" => LEDControlRule::Rainbow {
            speed: 10,
            step: 5,
            brightness: Brightness::new(100),
            update_frequency_ms: 50,
        },
        _ => LEDControlRule::Off,
    }
}

// A large LED selector; half the row's width, one of them selected at a time.
fn led_button(led: Signal<usize>, number: usize) -> impl IntoElement {
    let selected = move || led.get() == number;
    tab()
        .selected(selected)
        .on_press(move |_: &()| led.set(number))
        .flex_1()
        .h(px(96.0))
        .rounded(px(16.0))
        .items_center()
        .justify_center()
        .border_1()
        .border_color(move || {
            if selected() {
                theme().accent
            } else {
                theme().border
            }
        })
        .bg(move || {
            if selected() {
                theme().accent
            } else {
                theme().background
            }
        })
        .when(!is_terminal(), |v| {
            v.hover(move |s| {
                s.bg(move || {
                    if selected() {
                        theme().accent
                    } else {
                        theme().muted
                    }
                })
            })
        })
        .child(
            text(format!("Led {number}"))
                .text_size(px(20.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || {
                    if selected() {
                        theme().accent_foreground
                    } else {
                        theme().foreground
                    }
                }),
        )
}
