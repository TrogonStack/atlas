fn main() {
    if std::env::var_os("CARGO_FEATURE_EMBED").is_some() {
        println!("cargo:rerun-if-changed=../../../tsworkspace/webapps/studio/dist");
    }
}
