use embassy_rp::pio::program::pio_file;
use embassy_rp::pio::{
    Config, Direction, FifoJoin, Instance, LoadedProgram, Pin, Pio, PioPin, ShiftConfig, ShiftDirection, StateMachine,
};
use embassy_rp::Peri;

pub use embassy_rp::pio::InterruptHandler;

/// Configures PIO0 state machines 0 and 1 to drive WS2812 LEDs on the given pins.
pub fn init_ws2812<PIO: Instance>(
    mut pio: Pio<'static, PIO>,
    pin_0: Peri<'static, impl PioPin>,
    pin_1: Peri<'static, impl PioPin>,
) -> (StateMachine<'static, PIO, 0>, StateMachine<'static, PIO, 1>) {
    let prg = pio_file!("src/led/ws2812.pio");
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

fn ws2812_config<'d, PIO: Instance>(
    loaded: &LoadedProgram<'d, PIO>,
    pin: &Pin<'d, PIO>,
) -> Config<'d, PIO> {
    let mut cfg = Config::default();
    cfg.use_program(loaded, &[pin]);
    // 150 MHz / 8 MHz = 18.75
    cfg.clock_divider_x256 = (18 << 8) | 192;
    cfg.fifo_join = FifoJoin::TxOnly;
    cfg.shift_out = ShiftConfig {
        direction: ShiftDirection::Left,
        auto_fill: false,
        threshold: 32,
    };
    cfg
}
