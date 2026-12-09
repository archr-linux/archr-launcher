fn main() {
    // libmpv's client API, from the sysroot when cross-building.
    if std::env::var_os("CARGO_FEATURE_MPV").is_some() {
        println!("cargo:rustc-link-lib=mpv");
    }
}
