fn main() {
    // gives each Windows executable its icon; does nothing for other targets
    embed_resource::compile_for("assets/dabstick.rc", ["dabstick"], embed_resource::NONE)
        .manifest_optional()
        .unwrap();
    embed_resource::compile_for("assets/dabstick-gui.rc", ["dabstick-gui"], embed_resource::NONE)
        .manifest_optional()
        .unwrap();
    println!("cargo:rerun-if-changed=assets/dabstick.ico");
    println!("cargo:rerun-if-changed=assets/dabstick-gui.ico");
}
