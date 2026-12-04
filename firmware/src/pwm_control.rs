use embassy_rp::pwm::Pwm;
use embassy_time::{Duration, Ticker};
use core::sync::atomic::Ordering;

#[embassy_executor::task]
pub async fn tach_task(tachs: [Pwm<'static>; 8]) {
    const PULSES_PER_REV: u32 = 2;
    
    let mut last = [0u16; 8];
    let mut ticker = Ticker::every(Duration::from_secs(1));

    loop {
        ticker.next().await;
        for (i, tach) in tachs.iter().enumerate() {
            let now = tach.counter();
            let delta = now.wrapping_sub(last[i]) as u32;
            last[i] = now;
            crate::FAN_RPM[i].store(delta * 60 / PULSES_PER_REV, Ordering::Relaxed);
        }
    }
}
