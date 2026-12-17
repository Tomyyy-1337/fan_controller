#![no_std]
#![no_main]
#![allow(non_upper_case_globals)] 

use core::sync::atomic::AtomicU32;

use embassy_executor::Spawner;
use embassy_rp::{adc::{self, Adc}, bind_interrupts, dma, executor::Executor, gpio::Pull, multicore::{Stack, spawn_core1}, peripherals::{DMA_CH0, DMA_CH1, PIO0, PIO1, PIO2, USB}, pio::{self, Pio}, pwm::Pwm, usb};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, watch::Watch};
use fan_controller_api::shared::{FanDuty, LEDControlRule};
use panic_halt as _;
use static_cell::{ConstStaticCell, StaticCell};

use crate::{pwm::{pwm_control::{self, fan_config}, pwm_tach}, rgb::rgb_control};

mod rgb;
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
    DMA_IRQ_0 => dma::InterruptHandler<DMA_CH0>, dma::InterruptHandler<DMA_CH1>;
});

static FAN_VOLTAGE_mV: AtomicU32 = AtomicU32::new(0);
static FAN_CURRENT_mA: AtomicU32 = AtomicU32::new(0);
static FAN_POWER_mW: AtomicU32 = AtomicU32::new(0);
static TEMP_mC: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static FAN_RPM: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];

/// Target duty cycle per fan, set from USB and applied by `fan_control`.
static FAN_DUTY: Watch<CriticalSectionRawMutex, [FanDuty; 8], 1> = Watch::new_with([FanDuty::new(u16::MAX/2); 8]);
static LED_RULES_0: Watch<CriticalSectionRawMutex, LEDControlRule, 1> = Watch::new_with(LEDControlRule::Off);
static LED_RULES_1: Watch<CriticalSectionRawMutex, LEDControlRule, 1> = Watch::new_with(LEDControlRule::Off);

/// Measured speed per fan in RPM, updated once per second.

#[embassy_executor::main(executor = "embassy_rp::executor::Executor", entry = "cortex_m_rt::entry")]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    // Start core 1 for RGB control
    spawn_core1(p.CORE1, CORE1_STACK.take(), move || {
        // Start executor on core 1 
        let executor = CORE1_EXECUTOR.init(Executor::new());
        executor.run(|spawner| {
            // Init PIO for RGB control
            let pio_0 = Pio::new(p.PIO0, Irqs);
            let (pio_0_sm_0, pio_0_sm_1) = rgb_control::init_ws2812(pio_0, p.PIN_20, p.PIN_21);
            
            let dma_0 = dma::Channel::new(p.DMA_CH0, Irqs);
            let dma_1 = dma::Channel::new(p.DMA_CH1, Irqs);

            // Spawn the RGB control tasks
            spawner.spawn(rgb_control::rgb_control_task_0(pio_0_sm_0, dma_0).unwrap());
            spawner.spawn(rgb_control::rgb_control_task_1(pio_0_sm_1, dma_1).unwrap());
        })
    });
    
    // Spawn the USB interface task to act as a communication interface between the fan controller and the host system via USB
    spawner.spawn(usb_interface::usb_task(p.USB).unwrap());

    // Init ADC for analog readings
    let adc = Adc::new(p.ADC, Irqs, adc::Config::default());
    let analog_temp_1 = adc::Channel::new_pin(p.PIN_42, Pull::None);
    let analog_temp_2 = adc::Channel::new_pin(p.PIN_43, Pull::None);
    let analog_fan_current = adc::Channel::new_pin(p.PIN_44, Pull::None);
    let analog_fan_voltage = adc::Channel::new_pin(p.PIN_45, Pull::None);
    
    // Spawn the ADC readout task to periodically read analog values from the configured ADC channels
    spawner.spawn(analog_read::adc_readout_task(adc, analog_fan_current, analog_fan_voltage, analog_temp_1, analog_temp_2).unwrap());

    // Init PIO for tachometer readings
    let pio_1 = Pio::new(p.PIO1, Irqs);
    let pio_1_sm = pwm_tach::init_pio_block(pio_1, p.PIN_1, p.PIN_5, p.PIN_7, p.PIN_11);
    
    let pio_2 = Pio::new(p.PIO2, Irqs);
    let pio_2_sm = pwm_tach::init_pio_block(pio_2, p.PIN_29, p.PIN_33, p.PIN_35, p.PIN_39);
    
    // Spawn the PWM tachometer task to read fan speed from the PIO state machines
    spawner.spawn(pwm_tach::tach_pio(pio_1_sm, pio_2_sm).unwrap());

    // Init PWM for fan control
    let (Some(pwm_1a), Some(pwm_1b)) = Pwm::new_output_ab(p.PWM_SLICE1, p.PIN_2, p.PIN_3, fan_config()).split() else { panic!("Failed to split PWM slice 1") };
    let (Some(pwm_2a), Some(pwm_2b)) = Pwm::new_output_ab(p.PWM_SLICE4, p.PIN_8, p.PIN_9, fan_config()).split() else { panic!("Failed to split PWM slice 4") };
    let (Some(pwm_3a), Some(pwm_3b)) = Pwm::new_output_ab(p.PWM_SLICE7, p.PIN_30, p.PIN_31, fan_config()).split() else { panic!("Failed to split PWM slice 7") };
    let (Some(pwm_4a), Some(pwm_4b)) = Pwm::new_output_ab(p.PWM_SLICE10, p.PIN_36, p.PIN_37, fan_config()).split() else { panic!("Failed to split PWM slice 10") };

    // Spawn the PWM fan control task to control the speed of fans
    spawner.spawn(pwm_control::fan_control([pwm_1a, pwm_1b, pwm_2a, pwm_2b, pwm_3a, pwm_3b, pwm_4a, pwm_4b]).unwrap());
}
