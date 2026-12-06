#![no_std]
#![no_main]
#![allow(non_upper_case_globals)] 

use core::sync::atomic::{AtomicU8, AtomicU32};

use embassy_executor::Spawner;
use embassy_rp::{
    adc::{self, Adc}, bind_interrupts, executor::Executor, gpio::{self, Input, Pull}, multicore::{Stack, spawn_core1}, peripherals::{self, PIO0, PIO1, PIO2, USB}, pio::Pio, pwm::{Config as PwmConfig, InputMode, Pwm}, usb::InterruptHandler as UsbIrq,
};
use panic_halt as _;
use static_cell::{ConstStaticCell, StaticCell};

use crate::pwm::pwm_control;

mod pio;
mod usb;
mod analog_read;
mod pwm;

static CORE1_STACK: ConstStaticCell<Stack<8192>> = ConstStaticCell::new(Stack::new());
static CORE1_EXECUTOR: StaticCell<Executor> = StaticCell::new();

bind_interrupts!(struct Irqs {
    PIO0_IRQ_0 => pio::InterruptHandler<PIO0>;
    PIO1_IRQ_0 => pio::InterruptHandler<PIO1>;
    PIO2_IRQ_0 => pio::InterruptHandler<PIO2>;
    ADC_IRQ_FIFO => adc::InterruptHandler;
    USBCTRL_IRQ => UsbIrq<USB>;
    // IO_IRQ_BANK0 => gpio::InterruptHandler<peripherals::PIN_20>;
});

static FAN_VOLTAGE_mV: AtomicU32 = AtomicU32::new(0);
static FAN_CURRENT_mA: AtomicU32 = AtomicU32::new(0);
static FAN_POWER_mW: AtomicU32 = AtomicU32::new(0);
static TEMP: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

static DUTY: [AtomicU8; 8] = [const { AtomicU8::new(0) }; 8];

/// Measured speed per fan in RPM, updated once per second.
pub static FAN_RPM: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];

#[embassy_executor::main(executor = "embassy_rp::executor::Executor", entry = "cortex_m_rt::entry")]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    // Start core 1 for USB handling
    spawn_core1(p.CORE1, CORE1_STACK.take(), move || {
        let executor = CORE1_EXECUTOR.init(Executor::new());
        executor.run(|spawner| {
            spawner.spawn(usb::usb_task(p.USB).unwrap())
        })
    });

    // Init ADC for analog readings
    let adc = Adc::new(p.ADC, Irqs, adc::Config::default());
    let analog_temp_1 = adc::Channel::new_pin(p.PIN_42, Pull::None);
    let analog_temp_2 = adc::Channel::new_pin(p.PIN_43, Pull::None);
    let analog_fan_current = adc::Channel::new_pin(p.PIN_44, Pull::None);
    let analog_fan_voltage = adc::Channel::new_pin(p.PIN_45, Pull::None);
    
    spawner.spawn(analog_read::adc_readout_task(adc, analog_fan_current, analog_fan_voltage, analog_temp_1, analog_temp_2).unwrap());

    // Init PWM input for tachometer readings
    // let tach_1 = Pwm::new_input(p.PWM_SLICE0, p.PIN_1, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    // let tach_2 = Pwm::new_input(p.PWM_SLICE2, p.PIN_5, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    // let tach_3 = Pwm::new_input(p.PWM_SLICE3, p.PIN_7, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    // let tach_4 = Pwm::new_input(p.PWM_SLICE5, p.PIN_11, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    // let tach_5 = Pwm::new_input(p.PWM_SLICE6, p.PIN_29, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    // let tach_6 = Pwm::new_input(p.PWM_SLICE8, p.PIN_33, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    // let tach_7 = Pwm::new_input(p.PWM_SLICE9, p.PIN_35, Pull::None, InputMode::RisingEdge, PwmConfig::default());
    // let tach_8 = Pwm::new_input(p.PWM_SLICE11, p.PIN_39, Pull::None, InputMode::RisingEdge, PwmConfig::default());

    // spawner.spawn(pwm_control::tach_task([tach_1, tach_2, tach_3, tach_4, tach_5, tach_6, tach_7, tach_8]).unwrap());

    let pio1 = Pio::new(p.PIO1, Irqs);
    let pio2 = Pio::new(p.PIO2, Irqs);
    
    spawner.spawn(pwm_control::tach_pio(pio1, pio2, (p.PIN_1, p.PIN_5, p.PIN_7, p.PIN_11), (p.PIN_29, p.PIN_33, p.PIN_35, p.PIN_39)).unwrap());

    // Init PWM for fan control
    let _pwm_out_1_2 = Pwm::new_output_ab(p.PWM_SLICE1, p.PIN_2, p.PIN_3, fan_config());
    let _pwm_out_3_4 = Pwm::new_output_ab(p.PWM_SLICE4, p.PIN_8, p.PIN_9, fan_config());
    let _pwm_out_5_6 = Pwm::new_output_ab(p.PWM_SLICE7, p.PIN_30, p.PIN_31, fan_config());
    let _pwm_out_7_8 = Pwm::new_output_ab(p.PWM_SLICE10, p.PIN_36, p.PIN_37, fan_config());

    // Init PIO for RGB control
    let pio_0 = Pio::new(p.PIO0, Irqs);
    let (mut led_out_0, mut led_out_1) = pio::init_ws2812(pio_0, p.PIN_20, p.PIN_21);
    let _led_ch_0 = led_out_0.tx();
    let _led_ch_1 = led_out_1.tx();
}   

fn fan_config() -> PwmConfig {
    let mut cfg = PwmConfig::default();
    // 150 MHz / (5999 + 1) = 25 kHz, the standard frequency for 4-pin PWM fans.
    cfg.top = 5999;
    cfg.divider_x16 = 16; // divider 1.0
    cfg
}