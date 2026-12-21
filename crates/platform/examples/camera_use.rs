//! Says whether another program uses a capture device (device preview research R6):
//! `cargo run -p capturax-platform --example camera_use -- "mf:<symbolic link>"`.

fn main() {
    let id = std::env::args().nth(1).expect("the device id");
    let from = std::time::Instant::now();
    let used = capturax_platform::camera_used_by_others(&id);
    println!("used by others: {used} ({:?})", from.elapsed());
}
