use embassy_rp::gpio::Level;
use embassy_rp::mode::Async;
use embassy_rp::peripherals::PIO0;
use embassy_rp::pio::program::pio_file;
use embassy_rp::pio::{
    Config, Direction, FifoJoin, Instance, LoadedProgram, Pin, Pio, PioPin, ShiftConfig, ShiftDirection, StateMachine,
};
use embassy_rp::{Peri, dma};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::watch;
use embassy_futures::select::{select, Either};
use embassy_time::{Duration, Ticker};
use fan_controller_api::shared::{Color, LEDControlRule};

use crate::{LED_RULES_0, LED_RULES_1};

pub async fn rgb_control<const N: usize, const M: usize>(
    mut sm: StateMachine<'static, PIO0, N>,
    mut dma: dma::Channel<'static, Async>,
    mut rules_receiver: watch::Receiver<'_, CriticalSectionRawMutex, LEDControlRule, M>
) {
    const LED_COUNT: usize = 256;
    let mut led_buffer_0 = [0u32; LED_COUNT];
    let mut led_buffer_1 = [0u32; LED_COUNT];
    
    let mut write_buffer = &mut led_buffer_0;
    let mut send_buffer = &mut led_buffer_1;
    
    let mut led_rules = rules_receiver.get().await;
    let mut frame_index = 0;
    
    let mut timer = timer_for_rule(led_rules);
    // Initialize the send buffer with the current LED rules and ensure termination bit is set before starting the loop
    apply_led_rules(send_buffer, led_rules, frame_index);

    loop {
        frame_index = frame_index.wrapping_add(1);

        // Start DMA transfer of the current send buffer 
        let transfer = sm.tx().dma_push(&mut dma, send_buffer, false);
        // Apply the LED rules to the write buffer while the DMA transfer of the send buffer is in progress
        apply_led_rules(write_buffer, led_rules, frame_index);
        // Wait for the DMA transfer to complete before swapping the buffers
        transfer.await;
        // Swap pointers to write and send buffers 
        core::mem::swap(&mut write_buffer, &mut send_buffer);

        match select(
            rules_receiver.changed(), 
            timer.next()
        ).await {
            Either::First(new_rules) => {
                led_rules = new_rules;
                frame_index = 0;
                apply_led_rules(send_buffer, led_rules, frame_index); 
                timer = timer_for_rule(led_rules);
            },
            Either::Second(()) => {}
        }
    }
}

/// Returns a `Ticker` configured according to the specified LED control rule.
/// Static rules update once per second
/// Dynamic rules can have custom update frequencies
fn timer_for_rule(led_rules: LEDControlRule) -> Ticker {
    match led_rules {
        LEDControlRule::Rainbow { update_frequency_ms, .. } => {
            Ticker::every(Duration::from_millis(update_frequency_ms as u64))
        }
        _ => Ticker::every(Duration::from_secs(1)),
    }
}

fn apply_led_rules<const N: usize>(led_buffer: &mut [u32; N], led_rules: LEDControlRule, frame_index: u32) {
    match led_rules {
        LEDControlRule::Off => {
            led_buffer.fill(0);
        }
        LEDControlRule::Static { color, brightness } => {
            let color = color.scale(brightness).to_u32();
            for i in 0..N {
                led_buffer[i] = color;
            }
        }
        LEDControlRule::Rainbow { speed, step, brightness, .. } => {
            for i in 0..N {
                let pos = (frame_index as u8).wrapping_mul(speed).wrapping_add(i as u8 * step);
                let color = wheel(pos).scale(brightness);
                led_buffer[i] = color.to_u32();
            }
        }
    }
    add_termination_bit(led_buffer);
}

/// Maps a position on the color wheel (0-255) to an RGB color.
fn wheel(pos: u8) -> Color {
    let pos = 255 - pos;
    if pos < 85 {
        Color::rgb(255 - pos * 3, 0, pos * 3)
    } else if pos < 170 {
        let pos = pos - 85;
        Color::rgb(0, pos * 3, 255 - pos * 3)
    } else {
        let pos = pos - 170;
        Color::rgb(pos * 3, 255 - pos * 3, 0)
    }
}

// Add a 1 bit to last LED in the buffer to signal the end of the LED chain for the WS2812 protocol
fn add_termination_bit<const N: usize>(led_buffer: &mut [u32; N]) {
    if N > 0 {
        led_buffer[N - 1] |= 0xFF;
    }
}

#[embassy_executor::task]
pub async fn rgb_control_task_0(
    sm_0: StateMachine<'static, PIO0, 0>,
    dma_0: dma::Channel<'static, Async>,
) {
    let rules_receiver = LED_RULES_0.receiver().expect("Failed to get LED rules receiver 0");
    rgb_control(sm_0, dma_0, rules_receiver).await;
}

#[embassy_executor::task]
pub async fn rgb_control_task_1(
    sm_1: StateMachine<'static, PIO0, 1>,
    dma_1: dma::Channel<'static, Async>,
) {
    let rules_receiver = LED_RULES_1.receiver().expect("Failed to get LED rules receiver 1");
    rgb_control(sm_1, dma_1, rules_receiver).await;
}



/// Configures PIO0 state machines 0 and 1 to drive WS2812 LEDs on the given pins.
pub fn init_ws2812<PIO: Instance>(
    mut pio: Pio<'static, PIO>,
    pin_0: Peri<'static, impl PioPin>,
    pin_1: Peri<'static, impl PioPin>,
) -> (StateMachine<'static, PIO, 0>, StateMachine<'static, PIO, 1>) {
    let prg = pio_file!("src/rgb/ws2812.pio");
    let loaded = pio.common.load_program(&prg.program);
    let pin_0 = pio.common.make_pio_pin(pin_0);
    let pin_1 = pio.common.make_pio_pin(pin_1);

    let cfg_0 = ws2812_config(&loaded, &pin_0);
    pio.sm0.set_config(&cfg_0);
    pio.sm0.set_pin_dirs(Direction::Out, &[&pin_0]);
    pio.sm0.set_pins(Level::Low, &[&pin_0]);
    pio.sm0.set_enable(true);

    let cfg_1 = ws2812_config(&loaded, &pin_1);
    pio.sm1.set_config(&cfg_1);
    pio.sm1.set_pin_dirs(Direction::Out, &[&pin_1]);
    pio.sm1.set_pins(Level::Low, &[&pin_1]);
    pio.sm1.set_enable(true);
    
    (pio.sm0, pio.sm1)
}

fn ws2812_config<'d, PIO: Instance>(
    loaded: &LoadedProgram<'d, PIO>,
    pin: &Pin<'d, PIO>,
) -> Config<'d, PIO> {
    let mut cfg = Config::default();
    cfg.use_program(loaded, &[]);
    cfg.set_out_pins(&[pin]);
    cfg.set_set_pins(&[pin]);
    // 150 MHz / 20 MHz = 7.5
    cfg.clock_divider_x256 = (7 << 8) | 128; 
    cfg.fifo_join = FifoJoin::TxOnly;
    cfg.shift_out = ShiftConfig {
        direction: ShiftDirection::Left,
        auto_fill: false,
        threshold: 25,
    };
    cfg
}
