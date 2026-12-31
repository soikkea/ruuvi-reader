use crate::ruuvi::scan;

mod ruuvi;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(e) = scan().await {
        eprintln!("Scan failed with error: {e:#?}");
    }
}
