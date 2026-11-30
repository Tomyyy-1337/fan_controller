#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_rp::multicore::{spawn_core1, Stack};
use embassy_rp::{bind_interrupts, Peri};
// use embassy_rp::gpio::{Level, Output};
use embassy_rp::dma;
use embassy_rp::mode::Async;
use embassy_rp::peripherals::{DMA_CH0, DMA_CH1, PIO0};
use embassy_rp::pio::program::pio_file;
use embassy_rp::pio::{
    Config, Direction, FifoJoin, InterruptHandler, LoadedProgram, Pin, Pio, PioPin, ShiftConfig,
    ShiftDirection, StateMachine,
};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::watch::Watch;
use embassy_time::{with_timeout, Duration, Ticker};
use panic_halt as _;
use static_cell::StaticCell;

bind_interrupts!(struct Irqs {
    PIO0_IRQ_0 => InterruptHandler<PIO0>;
    DMA_IRQ_0 => dma::InterruptHandler<DMA_CH0>, dma::InterruptHandler<DMA_CH1>;
});

const LED_COUNT: usize = 512;
// 0 = off, 255 = full brightness.
const BRIGHTNESS: u8 = 64;

type Frames = Watch<CriticalSectionRawMutex, [u32; LED_COUNT + 1], 1>;

static FRAMES_0: Frames = Watch::new();
static FRAMES_1: Frames = Watch::new();

static CORE1_STACK: StaticCell<Stack<4096>> = StaticCell::new();
static EXECUTOR1: StaticCell<embassy_rp::executor::Executor> = StaticCell::new();

#[embassy_executor::task(pool_size = 2)]
async fn animate_task(frames: &'static Frames, interval_ms: u64) {
    let sender = frames.sender();
    let mut ticker = Ticker::every(Duration::from_millis(interval_ms));
    let mut shift = 0usize;
    loop {
        sender.send_modify(|slot| {
            let words = slot.get_or_insert([0u32; LED_COUNT + 1]);
            fill_frame(words, shift);
        });
        shift = (shift + 1) % LED_COUNT;
        ticker.next().await;
    }
}

#[embassy_executor::task(pool_size = 1)]
async fn led_task_0(sm: StateMachine<'static, PIO0, 0>, dma_ch: dma::Channel<'static, Async>, frames: &'static Frames) {
    run_led(sm, dma_ch, frames).await;
}

#[embassy_executor::task(pool_size = 1)]
async fn led_task_1(sm: StateMachine<'static, PIO0, 1>, dma_ch: dma::Channel<'static, Async>, frames: &'static Frames) {
    run_led(sm, dma_ch, frames).await;
}

/// Sends each new frame, resending the last one if none arrives within 1 second.
async fn run_led<const SM: usize>(
    mut sm: StateMachine<'static, PIO0, SM>,
    mut dma_ch: dma::Channel<'static, Async>,
    frames: &'static Frames,
) {
    let mut receiver = frames.receiver().unwrap();
    let mut words = [0u32; LED_COUNT + 1];
    loop {
        if let Ok(new_words) = with_timeout(Duration::from_secs(1), receiver.changed()).await {
            words = new_words;
        }
        sm.tx().dma_push(&mut dma_ch, &words, false).await;
    }
}

/// Fills a frame with the colors rotated by `shift` LEDs; the final word is the PIO reset marker.
fn fill_frame(words: &mut [u32; LED_COUNT + 1], shift: usize) {
    for (i, word) in words[..LED_COUNT].iter_mut().enumerate() {
        let slot = (i + shift) % LED_COUNT;
        let (r, g, b) = wheel((slot * 256 / LED_COUNT) as u8);
        *word = grb(scale(r), scale(g), scale(b));
    }
    words[LED_COUNT] = 1;
}

/// Scales a color channel by `BRIGHTNESS`.
fn scale(channel: u8) -> u8 {
    ((channel as u16 * BRIGHTNESS as u16) / 255) as u8
}

/// Packs an RGB color into the 32-bit word the PIO expects (GRB, MSB first, left-aligned).
fn grb(r: u8, g: u8, b: u8) -> u32 {
    ((g as u32) << 24) | ((r as u32) << 16) | ((b as u32) << 8)
}

/// Maps 0..=255 onto a hue cycle.
fn wheel(pos: u8) -> (u8, u8, u8) {
    let pos = 255 - pos;
    if pos < 85 {
        (255 - pos * 3, 0, pos * 3)
    } else if pos < 170 {
        let p = pos - 85;
        (0, p * 3, 255 - p * 3)
    } else {
        let p = pos - 170;
        (p * 3, 255 - p * 3, 0)
    }
}

fn ws2812_config<'d>(loaded: &LoadedProgram<'d, PIO0>, pin: &Pin<'d, PIO0>) -> Config<'d, PIO0> {
    let mut cfg = Config::default();
    cfg.use_program(loaded, &[pin]);
    // 150 MHz / 8 MHz = 18.75
    cfg.clock_divider_x256 = (18 << 8) | 192;
    cfg.fifo_join = FifoJoin::TxOnly;
    cfg.shift_out = ShiftConfig {
        threshold: 24,
        direction: ShiftDirection::Left,
        auto_fill: false,
    };
    cfg
}

/// Sets up PIO0 with one WS2812 program driving both strips, and returns their state machines and DMA channels.
fn init_pio(
    pio: Peri<'static, PIO0>,
    pin_0: Peri<'static, impl PioPin>,
    pin_1: Peri<'static, impl PioPin>,
) -> (
    StateMachine<'static, PIO0, 0>,
    StateMachine<'static, PIO0, 1>,
) {
    let mut pio = Pio::new(pio, Irqs);

    let prg = pio_file!("src/ws2812.pio");
    let loaded = pio.common.load_program(&prg.program);
    let pin_0 = pio.common.make_pio_pin(pin_0);
    let pin_1 = pio.common.make_pio_pin(pin_1);

    let cfg_0 = ws2812_config(&loaded, &pin_0);
    pio.sm0.set_config(&cfg_0);
    pio.sm0.set_pin_dirs(Direction::Out, &[&pin_0]);
    pio.sm0.set_enable(true);

    let cfg_1 = ws2812_config(&loaded, &pin_1);
    pio.sm1.set_config(&cfg_1);
    pio.sm1.set_pin_dirs(Direction::Out, &[&pin_1]);
    pio.sm1.set_enable(true);

    (pio.sm0, pio.sm1)
}

#[embassy_executor::main(executor = "embassy_rp::executor::Executor", entry = "cortex_m_rt::entry")]
async fn main(spawner: Spawner) {
    let peripherals = embassy_rp::init(Default::default());

    let (sm0, sm1) = init_pio(
        peripherals.PIO0, peripherals.PIN_0, peripherals.PIN_1,
    );

    spawn_core1(peripherals.CORE1, CORE1_STACK.init(Stack::new()), move || {
        let executor1 = EXECUTOR1.init(embassy_rp::executor::Executor::new());
        executor1.run(|spawner| {
            spawner.spawn(animate_task(&FRAMES_0, 100).unwrap());
            spawner.spawn(animate_task(&FRAMES_1, 150).unwrap());
        })
    });

    spawner.spawn(led_task_0(sm0, dma::Channel::new(peripherals.DMA_CH0, Irqs), &FRAMES_0).unwrap());
    spawner.spawn(led_task_1(sm1, dma::Channel::new(peripherals.DMA_CH1, Irqs), &FRAMES_1).unwrap());

    core::future::pending::<()>().await;
}

