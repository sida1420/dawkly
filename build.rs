fn main() {
    for path in [
        "assets/icon.ico",
        "packaging/windows/app.rc",
        "packaging/windows/app.manifest",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let version = format!("DAWKLY_VERSION=\"{}\"", env!("CARGO_PKG_VERSION"));
    if let Err(err) =
        embed_resource::compile_for_everything("packaging/windows/app.rc", &[version.as_str()])
            .manifest_required()
    {
        panic!("could not compile Windows resources: {err:?}");
    }
}
