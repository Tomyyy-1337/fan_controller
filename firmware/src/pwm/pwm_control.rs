use embassy_rp::pwm::{PwmOutput, SetDutyCycle};
use embassy_time::{Duration, Ticker};

#[embassy_executor::task]
pub async fn fan_control(mut outputs: [PwmOutput<'static>; 8]) {
    let mut ticker = Ticker::now_and_every(Duration::from_millis(100));

    loop {
        ticker.next().await;

        for out in outputs.iter_mut() {
            let percentage = 50; 
            let _ = out.set_duty_cycle_percent(percentage);
        }
    }
}