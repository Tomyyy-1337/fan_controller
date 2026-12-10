#![no_std]
#![no_main]
#![allow(non_upper_case_globals)] 

use core::sync::atomic::AtomicU32;

use embassy_executor::Spawner;
use embassy_rp::{
    adc::{self, Adc}, bind_interrupts, executor::Executor, gpio::Pull, multicore::{Stack, spawn_core1}, peripherals::{PIO0, PIO1, PIO2, USB}, pio::{self, Pio}, pwm::{Config as PwmConfig, Pwm}, usb,
};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, watch::Watch};
use fan_controller_api::shared::{FanDuty, LEDControlRule};
use panic_halt as _;
use static_cell::{ConstStaticCell, StaticCell};

use crate::pwm::{pwm_control, pwm_tach};

mod led;
mod usb_interface;
mod analog_read;
mod pwm;

static CORE1_STACK: ConstStaticCell<Stack<8192>> = ConstStaticCell::new(Stack::new());
static CORE1_EXECUTOR: StaticCell<Executor> = StaticCell::new();

bind_interrupts!(struct Irqs {
    PIO0_IRQ_0 => pio::InterruptHandler<PIO0>;
    PIO1_IRQ_0 => pio::InterruptHandler<PIO1>;
    PIO2_IRQ_0 => pio::InterruptHandler<PIO2>;
    ADC_IRQ_FIFO => adc::InterruptHandler;
    USBCTRL_IRQ => usb::InterruptHandler<USB>;
});

static FAN_VOLTAGE_mV: AtomicU32 = AtomicU32::new(0);
static FAN_CURRENT_mA: AtomicU32 = AtomicU32::new(0);
static FAN_POWER_mW: AtomicU32 = AtomicU32::new(0);
static TEMP_mC: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static FAN_RPM: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];

/// Target duty cycle per fan, set from USB and applied by `fan_control`.
static FAN_DUTY: Watch<CriticalSectionRawMutex, [FanDuty; 8], 1> = Watch::new();
static LED_RULES: Watch<CriticalSectionRawMutex, [LEDControlRule; 2], 1> = Watch::new();

/// Measured speed per fan in RPM, updated once per second.

#[embassy_executor::main(executor = "embassy_rp::executor::Executor", entry = "cortex_m_rt::entry")]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    // Send initial values to the watches
    FAN_DUTY.sender().send([FanDuty::new(50); 8]);
    LED_RULES.sender().send([LEDControlRule::Off; 2]);

    // Start core 1 for USB handling
    spawn_core1(p.CORE1, CORE1_STACK.take(), move || {
        let executor = CORE1_EXECUTOR.init(Executor::new());
        executor.run(|spawner| {
            spawner.spawn(usb_interface::usb_task(p.USB).unwrap())
        })
    });

    // Init ADC for analog readings
    let adc = Adc::new(p.ADC, Irqs, adc::Config::default());
    let analog_temp_1 = adc::Channel::new_pin(p.PIN_42, Pull::None);
    let analog_temp_2 = adc::Channel::new_pin(p.PIN_43, Pull::None);
    let analog_fan_current = adc::Channel::new_pin(p.PIN_44, Pull::None);
    let analog_fan_voltage = adc::Channel::new_pin(p.PIN_45, Pull::None);
    
    spawner.spawn(analog_read::adc_readout_task(adc, analog_fan_current, analog_fan_voltage, analog_temp_1, analog_temp_2).unwrap());

    // Init PIO for tachometer readings
    let pio1 = Pio::new(p.PIO1, Irqs);
    let pio_state_machines_a = pwm_tach::init_pio_block(pio1, p.PIN_1, p.PIN_5, p.PIN_7, p.PIN_11);
    
    let pio2 = Pio::new(p.PIO2, Irqs);
    let pio_state_machines_b = pwm_tach::init_pio_block(pio2, p.PIN_29, p.PIN_33, p.PIN_35, p.PIN_39);
    
    spawner.spawn(pwm_tach::tach_pio(pio_state_machines_a, pio_state_machines_b).unwrap());

    // Init PWM for fan control
    let (Some(pwm_1a), Some(pwm_1b)) = Pwm::new_output_ab(p.PWM_SLICE1, p.PIN_2, p.PIN_3, fan_config()).split() else { panic!("Failed to split PWM slice 1") };
    let (Some(pwm_2a), Some(pwm_2b)) = Pwm::new_output_ab(p.PWM_SLICE4, p.PIN_8, p.PIN_9, fan_config()).split() else { panic!("Failed to split PWM slice 4") };
    let (Some(pwm_3a), Some(pwm_3b)) = Pwm::new_output_ab(p.PWM_SLICE7, p.PIN_30, p.PIN_31, fan_config()).split() else { panic!("Failed to split PWM slice 7") };
    let (Some(pwm_4a), Some(pwm_4b)) = Pwm::new_output_ab(p.PWM_SLICE10, p.PIN_36, p.PIN_37, fan_config()).split() else { panic!("Failed to split PWM slice 10") };

    spawner.spawn(pwm_control::fan_control([pwm_1a, pwm_1b, pwm_2a, pwm_2b, pwm_3a, pwm_3b, pwm_4a, pwm_4b]).unwrap());

    // Init PIO for RGB control
    let pio_0 = Pio::new(p.PIO0, Irqs);
    let (mut led_out_0, mut led_out_1) = led::init_ws2812(pio_0, p.PIN_20, p.PIN_21);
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