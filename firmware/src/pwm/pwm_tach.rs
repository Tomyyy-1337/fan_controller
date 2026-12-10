use embassy_rp::{Peri, peripherals::{PIO1, PIO2}, pio::{Common, Config, Direction, Instance, LoadedProgram, Pio, PioPin, ShiftConfig, StateMachine, program::pio_file}};
use embassy_time::{Duration, Ticker};
use core::sync::atomic::Ordering;

const PIO_CLK_DIV: u32 = 128;

fn read_rpm<PIO: Instance, const SM: usize>(sm: &mut StateMachine<'static, PIO, SM>) -> u32 {
    const PIO_CLK_HZ: u64 = 150_000_000 / (PIO_CLK_DIV as u64); // Adjusted for clock divider
    const PIO_CYCLES_PER_COUNT: u32 = 2; // Pio cycles per increment of the counter
    const OVERHEAD_INSTRUCTIONS: u32 = 15; // Additional instructions executed by the PIO program before counting starts
    const COUNT_OFFSET: u32 = OVERHEAD_INSTRUCTIONS / PIO_CYCLES_PER_COUNT; // Count offset per phase 
    const COMBINED_COUNT_OFFSET: u32 = 4 * COUNT_OFFSET + 1; // Combined count offset for all four phases plus one extra cycle for counter reset in pio
    const COUNT_MASK: u32 = 0b00000000_00000000_11111111_11111111; // Mask for relevant bits of the counter value

    let count_0 = sm.get_rxf_entry(0) & COUNT_MASK;
    
    if count_0 == 0 {
        return 0;
    }

    let count_1 = sm.get_rxf_entry(1) & COUNT_MASK;
    let count_2 = sm.get_rxf_entry(2) & COUNT_MASK;
    let count_3 = sm.get_rxf_entry(3) & COUNT_MASK;

    let count = count_0 + count_1 + count_2 + count_3 + COMBINED_COUNT_OFFSET;
    ((60 * PIO_CLK_HZ) / (count as u64 * PIO_CYCLES_PER_COUNT as u64)) as u32
}

#[embassy_executor::task]
pub async fn tach_pio(
    mut a: (StateMachine<'static, PIO1, 0>, StateMachine<'static, PIO1, 1>, StateMachine<'static, PIO1, 2>, StateMachine<'static, PIO1, 3>),
    mut b: (StateMachine<'static, PIO2, 0>, StateMachine<'static, PIO2, 1>, StateMachine<'static, PIO2, 2>, StateMachine<'static, PIO2, 3>),
) {
    let mut ticker = Ticker::now_and_every(Duration::from_millis(100));

    loop {
        ticker.next().await;

        let rpms = [
            read_rpm(&mut a.0),
            read_rpm(&mut a.1),
            read_rpm(&mut a.2),
            read_rpm(&mut a.3),
            read_rpm(&mut b.0),
            read_rpm(&mut b.1),
            read_rpm(&mut b.2),
            read_rpm(&mut b.3),
        ];

        for (fan_index, rpm) in rpms.into_iter().enumerate() {
            crate::FAN_RPM[fan_index].store(rpm, Ordering::Relaxed);
        }
    }
}

/// Loads the tach program once and starts all four state machines, each on its own pin.
pub fn init_pio_block<PIO: Instance>(
    pio: Pio<'static, PIO>,
    pin0: Peri<'static, impl PioPin>,
    pin1: Peri<'static, impl PioPin>,
    pin2: Peri<'static, impl PioPin>,
    pin3: Peri<'static, impl PioPin>,
) -> (
    StateMachine<'static, PIO, 0>,
    StateMachine<'static, PIO, 1>,
    StateMachine<'static, PIO, 2>,
    StateMachine<'static, PIO, 3>,
) {
    let Pio { mut common, mut sm0, mut sm1, mut sm2, mut sm3, .. } = pio;
    let prg = pio_file!("src/pwm/pwm_tach.pio");
    let loaded = common.load_program(&prg.program);

    configure_statemachine(&mut common, &loaded, &mut sm0, pin0);
    configure_statemachine(&mut common, &loaded, &mut sm1, pin1);
    configure_statemachine(&mut common, &loaded, &mut sm2, pin2);
    configure_statemachine(&mut common, &loaded, &mut sm3, pin3);

    (sm0, sm1, sm2, sm3)
}

fn configure_statemachine<PIO: Instance, const SM: usize>(
    common: &mut Common<'static, PIO>,
    loaded: &LoadedProgram<'static, PIO>,
    sm: &mut StateMachine<'static, PIO, SM>,
    pin: Peri<'static, impl PioPin>,
) {
    let pin = common.make_pio_pin(pin);

    let mut cfg = Config::default();   
    cfg.use_program(loaded, &[]);
    cfg.set_jmp_pin(&pin);
    cfg.set_in_pins(&[&pin]);
    cfg.clock_divider_x256 = PIO_CLK_DIV << 8;
    
    cfg.fifo_join = embassy_rp::pio::FifoJoin::RxAsStatus;
    cfg.shift_out = ShiftConfig {
        direction: embassy_rp::pio::ShiftDirection::Right,
        auto_fill: false,
        ..Default::default()
    };
    cfg.shift_in = ShiftConfig {
        direction: embassy_rp::pio::ShiftDirection::Left,
        auto_fill: false,
        ..Default::default()
    };
    
    sm.set_config(&cfg);
    sm.set_pin_dirs(Direction::In, &[&pin]);
    sm.set_enable(true);
}
