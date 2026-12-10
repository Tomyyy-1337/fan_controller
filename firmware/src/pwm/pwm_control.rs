use embassy_rp::pwm::{PwmOutput, SetDutyCycle};

use crate::FAN_DUTY;

#[embassy_executor::task]
pub async fn fan_control(mut pwm_outputs: [PwmOutput<'static>; 8]) {
    let mut rx = FAN_DUTY.receiver().expect("FAN_DUTY has a single receiver");

    loop {
        let duties = rx.changed().await;

        for (out, duty) in pwm_outputs.iter_mut().zip(duties) {
            let _ = out.set_duty_cycle_fraction(duty.duty(), u16::MAX);
        }
    }
}