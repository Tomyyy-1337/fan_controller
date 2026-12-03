use std::time::Duration;
use tokio::runtime::LocalOptions;

async fn poll_device() {
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    loop {
        interval.tick().await;
        println!("poll");
    }
}

fn main() {
    tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(16)
        .enable_all()
        .build_local(LocalOptions::default())
        .unwrap()
        .block_on(async {
            tokio::task::spawn_local(poll_device());
            
            tokio::signal::ctrl_c().await.expect("failed to listen for ctrl-c");
        });
}