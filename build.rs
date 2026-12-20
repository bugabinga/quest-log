//! Rebuild compile-time assets and migrations when files are added or changed.
fn main() {
    println!("cargo:rerun-if-changed=static");
    println!("cargo:rerun-if-changed=migrations");
}
