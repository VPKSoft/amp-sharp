fn main() {
    // The migrations are embedded into the crate.
    println!("cargo:rerun-if-changed=migrations");
}
