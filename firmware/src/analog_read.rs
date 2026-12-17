#![allow(non_snake_case)]

use core::sync::atomic::Ordering;

use embassy_rp::{adc::{Adc, Channel}, mode::Async};
use embassy_time::{Duration, Ticker};

#[embassy_executor::task]
pub async fn adc_readout_task(
    mut adc: Adc<'static, Async>,
    mut fan_current: Channel<'static>,
    mut fan_voltage: Channel<'static>,
    mut analog_temp_1: Channel<'static>,
    mut analog_temp_2: Channel<'static>,
) {
    // Duration of one measurement cycle in milliseconds
    const DURATION_MS: u64 = 1000;
    // Samples per measurement cycle
    const NUM_SAMPLES: usize = 20;

    let mut timer = Ticker::now_and_every(Duration::from_millis(DURATION_MS / NUM_SAMPLES as u64));  

    loop {
        let mut current_sum_raw: u32 = 0;
        let mut voltage_sum_raw: u32 = 0;
        let mut temp_1_sum_raw: u32 = 0;
        let mut temp_2_sum_raw: u32 = 0;

        for _ in 0..NUM_SAMPLES {    
            timer.next().await;

            let voltage_raw: u16 = adc.read(&mut fan_voltage).await.unwrap_or(0);
            voltage_sum_raw += voltage_raw as u32;
            
            let current_raw: u16 = adc.read(&mut fan_current).await.unwrap_or(0);
            current_sum_raw += current_raw as u32;

            let temp_1_raw: u16 = adc.read(&mut analog_temp_1).await.unwrap_or(0);
            temp_1_sum_raw += temp_1_raw as u32;

            let temp_2_raw: u16 = adc.read(&mut analog_temp_2).await.unwrap_or(0);
            temp_2_sum_raw += temp_2_raw as u32;            
        }

        const CURRENT_CONVERSION_FACTOR: u32 = 2;

        let current_avg_mA: u32 = raw_to_millivolts(current_sum_raw / NUM_SAMPLES as u32) * CURRENT_CONVERSION_FACTOR;
        let volts_avg_mV: u32 = raw_to_millivolts(voltage_sum_raw / NUM_SAMPLES as u32);
        let power_avg_mW: u32 = volts_avg_mV * current_avg_mA / 1000;
        let temp_1_avg: u32 = libm::roundevenf(raw_to_temp(temp_1_sum_raw / NUM_SAMPLES as u32) * 1000.0) as u32;
        let temp_2_avg: u32 = libm::roundevenf(raw_to_temp(temp_2_sum_raw / NUM_SAMPLES as u32) * 1000.0) as u32;
        
        crate::FAN_VOLTAGE_mV.store(volts_avg_mV * 6, Ordering::Relaxed);
        crate::FAN_CURRENT_mA.store(current_avg_mA * 2, Ordering::Relaxed);
        crate::FAN_POWER_mW.store(power_avg_mW, Ordering::Relaxed);
        crate::TEMP_mC[0].store(temp_1_avg, Ordering::Relaxed);
        crate::TEMP_mC[1].store(temp_2_avg, Ordering::Relaxed);
    }
}

fn raw_to_millivolts(raw: u32) -> u32 {
    const ADC_FULL_SCALE: u32 = 4095;
    const ADC_VREF_MV: u32 = 3300;

    ((raw * ADC_VREF_MV + ADC_FULL_SCALE / 2) as u64 / ADC_FULL_SCALE as u64) as u32
}

// Convert raw ADC value to temperature in °C (10k NTC, B = 3950, 10k pull-down)
fn raw_to_temp(raw: u32) -> f32 {
    const R_FIXED: f32 = 10_000.0;
    const R0: f32 = 10_000.0;
    const T0: f32 = 298.15;
    const B: f32 = 3950.0;
    const VREF: f32 = 3.3;

    let v = raw_to_millivolts(raw) as f32 / 1000.0; 
    let r_ntc = R_FIXED * (VREF / v - 1.0);
    let inv_t = 1.0 / T0 + libm::logf(r_ntc / R0) / B;
    1.0 / inv_t - 273.15
}