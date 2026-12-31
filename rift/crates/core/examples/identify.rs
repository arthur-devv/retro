//! Says which game each of these files is.

fn main() {
    for path in std::env::args().skip(1) {
        let ids = rift_core::projects::identify::ids(path.as_ref());
        println!(
            "{:<40} {}",
            ids.join(" "),
            path.rsplit('/').next().unwrap_or("")
        );
    }
}
