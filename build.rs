fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=ride.ico");
        println!("cargo:rerun-if-changed=ride.rc");
        embed_resource::compile_for("ride.rc", ["ride"], embed_resource::NONE).manifest_required().expect("failed to embed the RIDE icon");
    }
}
