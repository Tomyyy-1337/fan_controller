#![no_std]
#![no_main]

use core::array;
use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_rp::adc::{self, Adc, Channel};
use embassy_rp::bind_interrupts;
use embassy_rp::executor::Executor;
use embassy_rp::gpio::Pull;
use embassy_rp::multicore::{spawn_core1, Stack};
use embassy_rp::peripherals::{PIO0, USB};
use embassy_rp::pio::program::pio_file;
use embassy_rp::pio::{
    Config, Direction, FifoJoin, InterruptHandler, LoadedProgram, Pin, Pio, ShiftConfig,
    ShiftDirection,
};
use embassy_rp::pwm::{Config as PwmConfig, InputMode, Pwm};
use embassy_rp::usb::{Driver, InterruptHandler as UsbIrq};
use embassy_rp::Peri;
use embassy_usb::driver::{Endpoint, EndpointIn, EndpointOut};
use embassy_usb::{Builder, Config as UsbConfig, EndpointOptions};
use panic_halt as _;
use postcard::experimental::max_size::MaxSize;
use static_cell::{ConstStaticCell, StaticCell};

use fan_controller_api::{Command, ErrorKind, Response};

static CORE1_STACK: ConstStaticCell<Stack<8192>> = ConstStaticCell::new(Stack::new());
static CORE1_EXECUTOR: StaticCell<Executor> = StaticCell::new();

bind_interrupts!(struct Irqs {
    PIO0_IRQ_0 => InterruptHandler<PIO0>;
    ADC_IRQ_FIFO => adc::InterruptHandler;
    USBCTRL_IRQ => UsbIrq<USB>;
});

/// Measured temperature
pub static TEMP: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

/// Target duty per fan in percent (0-100)
pub static DUTY: [AtomicU8; 8] = [const { AtomicU8::new(50) }; 8];

/// Measured speed per fan in RPM, updated once per second.
pub static FAN_RPM: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];

static CONFIG_DESCRIPTOR: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
static BOS_DESCRIPTOR: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
static MSOS_DESCRIPTOR: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
static CONTROL_BUF: ConstStaticCell<[u8; 64]> = ConstStaticCell::new([0; 64]);

fn handle_command(cmd: Command) -> Response {
    match cmd {
        Command::GetStatus => Response::Status {
            temp: array::from_fn(|f| TEMP[f].load(Ordering::Relaxed)),
            duty: array::from_fn(|f| DUTY[f].load(Ordering::Relaxed)),
            rpm: array::from_fn(|f| FAN_RPM[f].load(Ordering::Relaxed)),
        },
        Command::SetFanRule { fan, .. } => {
            if (fan as usize) < DUTY.len() {
                // Todo 
                Response::Ack
            } else {
                Response::Error(ErrorKind::InvalidFan)
            }
        },
        Command::SetLEDRule { .. } => {
            // TODO
            Response::Ack
        }
    }
}

#[embassy_executor::task]
async fn usb_task(usb: Peri<'static, USB>) {
    let driver = Driver::new(usb, Irqs);

    // 0x1209 is pid.codes' test VID. Use your own PID for a real product.
    let mut config = UsbConfig::new(0x1209, 0x0001);
    config.manufacturer = Some("Tom Passberg");
    config.product = Some("Fan Controller");
    config.serial_number = Some("0001");
    config.max_power = 100;
    config.max_packet_size_0 = 64;

    let mut builder = Builder::new(
        driver,
        config,
        CONFIG_DESCRIPTOR.take(),
        BOS_DESCRIPTOR.take(),
        MSOS_DESCRIPTOR.take(),
        CONTROL_BUF.take()
    );

    // Vendor-specific class (0xFF), so no OS driver claims it.
    let mut func = builder.function(0xFF, 0, 0);
    let mut iface = func.interface();
    let mut alt = iface.alt_setting(0xFF, 0, 0, None);
    let mut read_ep = alt.endpoint_bulk_out(None, EndpointOptions::default());
    let mut write_ep = alt.endpoint_bulk_in(None, EndpointOptions::default());
    drop(func);

    let mut usb = builder.build();
    let usb_fut = usb.run();

    // Each postcard-encoded message is one USB transfer. The driver splits it into 64-byte
    // packets, and the host must end a message that is a multiple of 64 bytes with a zero-length packet.
    let io_fut = async {
        let mut buf = [0u8; Command::POSTCARD_MAX_SIZE];
        let mut reply = [0u8; Response::POSTCARD_MAX_SIZE];
        loop {
            read_ep.wait_enabled().await;
            while let Ok(n) = read_ep.read_transfer(&mut buf).await {
                let response = match postcard::from_bytes::<Command>(&buf[..n]) {
                    Ok(cmd) => handle_command(cmd),
                    Err(_) => Response::Error(ErrorKind::Decode),
                };
                let Ok(len) = postcard::to_slice(&response, &mut reply).map(|s| s.len()) else {
                    continue;
                };
                if write_ep.write_transfer(&reply[..len], true).await.is_err() {
                    break;
                }
            }
        }
    };

    join(usb_fut, io_fut).await;
}

#[embassy_executor::main(executor = "embassy_rp::executor::Executor", entry = "cortex_m_rt::entry")]
async fn main(_spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    // Start core 1 for USB handling
    spawn_core1(p.CORE1, CORE1_STACK.take(), move || {
        let executor = CORE1_EXECUTOR.init(Executor::new());
        executor.run(|spawner| {
            spawner.spawn(usb_task(p.USB).unwrap())
        })
    });

    // Init ADC for analog readings
    let _adc = Adc::new(p.ADC, Irqs, adc::Config::default());
    let _analog_fan_current = Channel::new_pin(p.PIN_42, Pull::None);
    let _analog_fan_voltage = Channel::new_pin(p.PIN_43, Pull::None);
    let _analog_temp_1 = Channel::new_pin(p.PIN_44, Pull::None);
    let _analog_temp_2 = Channel::new_pin(p.PIN_45, Pull::None);

    // Init PWM for fan control
    let _pwm_out_1_2 = Pwm::new_output_ab(p.PWM_SLICE1, p.PIN_2, p.PIN_3, fan_config());
    let _pwm_out_3_4 = Pwm::new_output_ab(p.PWM_SLICE4, p.PIN_8, p.PIN_9, fan_config());
    let _pwm_out_5_6 = Pwm::new_output_ab(p.PWM_SLICE7, p.PIN_30, p.PIN_31, fan_config());
    let _pwm_out_7_8 = Pwm::new_output_ab(p.PWM_SLICE10, p.PIN_36, p.PIN_37, fan_config());

    // Init PWM for tachometer readings
    let _tach_1 = Pwm::new_input(p.PWM_SLICE0, p.PIN_1, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    let _tach_2 = Pwm::new_input(p.PWM_SLICE2, p.PIN_5, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    let _tach_3 = Pwm::new_input(p.PWM_SLICE3, p.PIN_7, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    let _tach_4 = Pwm::new_input(p.PWM_SLICE5, p.PIN_11, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    let _tach_5 = Pwm::new_input(p.PWM_SLICE6, p.PIN_29, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    let _tach_6 = Pwm::new_input(p.PWM_SLICE8, p.PIN_33, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    let _tach_7 = Pwm::new_input(p.PWM_SLICE9, p.PIN_35, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    let _tach_8 = Pwm::new_input(p.PWM_SLICE11, p.PIN_39, Pull::None, InputMode::RisingEdge, PwmConfig::default());

    // Init PIO for RGB control
    let mut pio = Pio::new(p.PIO0, Irqs);
    let prg = pio_file!("src/ws2812.pio");
    let loaded = pio.common.load_program(&prg.program);
    let pin_0 = pio.common.make_pio_pin(p.PIN_20);
    let pin_1 = pio.common.make_pio_pin(p.PIN_22);

    let cfg_0 = ws2812_config(&loaded, &pin_0);
    pio.sm0.set_config(&cfg_0);
    pio.sm0.set_pin_dirs(Direction::Out, &[&pin_0]);
    pio.sm0.set_enable(true);

    let cfg_1 = ws2812_config(&loaded, &pin_1);
    pio.sm1.set_config(&cfg_1);
    pio.sm1.set_pin_dirs(Direction::Out, &[&pin_1]);
    pio.sm1.set_enable(true);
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

fn fan_config() -> PwmConfig {
    let mut cfg = PwmConfig::default();
    // 150 MHz / (5999 + 1) = 25 kHz, the standard frequency for 4-pin PWM fans.
    cfg.top = 5999;
    cfg.divider_x16 = 16; // divider 1.0
    cfg
}