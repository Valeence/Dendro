//! Writes the hash of the sensor reader into the program, which starts no other one.

use sha2::{Digest, Sha256};

fn main() {
    // Made on Windows by `scripts/sensors.mjs`. Without it everything else still builds, and the
    // program says that it is missing.
    let file = "../../../release/DendroPCSensors.exe";
    println!("cargo:rerun-if-changed={file}");
    let hash: String = std::fs::read(file).map_or_else(
        |_| String::new(),
        |content| {
            let hash = Sha256::digest(content);
            hash.iter().map(|byte| format!("{byte:02x}")).collect()
        },
    );
    println!("cargo:rustc-env=SENSORS_SHA256={hash}");
    tauri_build::build();
}
