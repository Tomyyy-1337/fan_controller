use embassy_rp::{Peri, peripherals::{PIN_1, PIN_5, PIN_7, PIN_11, PIN_29, PIN_33, PIN_35, PIN_39, PIO1, PIO2}, pio::{Common, Config, Direction, Instance, LoadedProgram, Pio, PioPin, ShiftConfig, StateMachine, program::pio_file}};
use embassy_time::{Duration, Ticker};
use core::sync::atomic::Ordering;

fn read_rpm<PIO: Instance, const SM: usize>(sm: &mut StateMachine<'static, PIO, SM>) -> u32 {
    const PIO_CLK_HZ: u64 = 150_000_000;
    const PULSES_PER_REV: u64 = 2;
    const PIO_CYCLES_PER_COUNT: u64 = 2;
    const COUNT_OFFSET: u32 = 14 / PIO_CYCLES_PER_COUNT as u32; 
    const COMBINED_COUNT_OFFSET: u32 = 4 * COUNT_OFFSET + 1;
    const COUNT_MASK: u32 = 0x07FF_FFFF;
    const COUNT_ITERATIONS: u64 = 2;

    let count_0 = sm.get_rxf_entry(0) & COUNT_MASK;
    
    if count_0 == 0 {
        return 0;
    }

    let count_1 = sm.get_rxf_entry(1) & COUNT_MASK;
    let count_2 = sm.get_rxf_entry(2) & COUNT_MASK;
    let count_3 = sm.get_rxf_entry(3) & COUNT_MASK;

    let count = count_0 + count_1 + count_2 + count_3 + COMBINED_COUNT_OFFSET;
    (60 * PIO_CLK_HZ * COUNT_ITERATIONS / (count as u64 * PIO_CYCLES_PER_COUNT * PULSES_PER_REV)) as u32
}

#[embassy_executor::task]
pub async fn tach_pio(
    pio1: Pio<'static, PIO1>,
    pio2: Pio<'static, PIO2>,
    pins1: (Peri<'static, PIN_1>, Peri<'static, PIN_5>, Peri<'static, PIN_7>, Peri<'static, PIN_11>),
    pins2: (Peri<'static, PIN_29>, Peri<'static, PIN_33>, Peri<'static, PIN_35>, Peri<'static, PIN_39>),
) {
    let (mut a0, mut a1, mut a2, mut a3) = init_pio_block(pio1, pins1.0, pins1.1, pins1.2, pins1.3);
    let (mut b0, mut b1, mut b2, mut b3) = init_pio_block(pio2, pins2.0, pins2.1, pins2.2, pins2.3);

    let mut ticker = Ticker::now_and_every(Duration::from_millis(100));

    loop {
        ticker.next().await;

        let rpms = [
            read_rpm(&mut a0),
            read_rpm(&mut a1),
            read_rpm(&mut a2),
            read_rpm(&mut a3),
            read_rpm(&mut b0),
            read_rpm(&mut b1),
            read_rpm(&mut b2),
            read_rpm(&mut b3),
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
    let prg = pio_file!("src/pwm/pwm_readout.pio");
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

// #[embassy_executor::task]
// pub async fn tach_task_pwm_controller(tachs: [Pwm<'static>; 8]) {
//     const PULSES_PER_REV: u32 = 2;
    
//     let mut last = [0u16; 8];
//     let mut ticker = Ticker::every(Duration::from_secs(1));

//     loop {
//         ticker.next().await;
//         for (i, tach) in tachs.iter().enumerate() {
//             let now = tach.counter();
//             let delta = now.wrapping_sub(last[i]) as u32;
//             last[i] = now;
//             crate::FAN_RPM[i].store(delta * 60 / PULSES_PER_REV, Ordering::Relaxed);
//         }
//     }
// }

// #[embassy_executor::task]
// pub async fn tach_task_cpu_time_measurement(mut tach: Input<'static, Async>, fan_index: usize) {
//     let mut ticker = Ticker::every(Duration::from_millis(100));

//     loop {
//         ticker.next().await;

//         // Wait for high state in case the pin is already low
//         // If no fan is connected, this will wait indefinitely
//         tach.wait_for_high().await; 
//         //Wait for first tach pulse
//         tach.wait_for_low().await;
//         let start = Instant::now();
//         // Wait for end of the tach pulse
//         tach.wait_for_high().await;
//         // Wait for the next tach pulse
//         tach.wait_for_low().await;
//         let elapsed = start.elapsed();
        
//         let rpm = 60_000 / elapsed.as_millis() as u32;
//         crate::FAN_RPM[fan_index].store(rpm, Ordering::Relaxed);
//     }
// }

