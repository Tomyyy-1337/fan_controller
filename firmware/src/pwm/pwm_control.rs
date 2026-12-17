use embassy_rp::pwm::{self, PwmOutput, SetDutyCycle};

use crate::FAN_DUTY;

#[embassy_executor::task]
pub async fn fan_control(mut pwm_outputs: [PwmOutput<'static>; 8]) {
    let mut rx = FAN_DUTY.receiver().expect("FAN_DUTY has a single receiver");
    
    let mut duties = rx.get().await;
    loop {
        for (out, duty) in pwm_outputs.iter_mut().zip(duties) {
            let _ = out.set_duty_cycle_fraction(duty.duty(), u16::MAX);
        }
        duties = rx.changed().await;
    }
}

pub fn fan_config() -> pwm::Config     {
    let mut cfg = pwm::Config::default();
    cfg.top = 5999;
    cfg.divider_x16 = 16; // divider 1.0
    cfg.phase_correct = false;
    // Duty 0 should mean fan at 100%, so invert the output polarity.
    cfg.invert_a = true;
    cfg.invert_b = true;
    cfg
}