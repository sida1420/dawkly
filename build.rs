fn main() {
    for path in [
        "assets/icon.ico",
        "packaging/windows/app.rc",
        "packaging/windows/app.manifest",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let version = format!("DAWKLY_VERSION=\"{}\"", env!("CARGO_PKG_VERSION"));
    embed_resource::compile_for_everything("packaging/windows/app.rc", &[version.as_str()])
        .manifest_required()
        .expect("could not compile Windows resources");
}
