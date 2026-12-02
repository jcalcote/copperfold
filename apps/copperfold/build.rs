fn main() {
    println!("cargo:rerun-if-changed=copperfold.rc");
    println!("cargo:rerun-if-changed=assets/icons/copperfold.ico");
    embed_resource::compile_for("copperfold.rc", ["copperfold"], embed_resource::NONE)
        .manifest_optional()
        .expect("could not compile the Copperfold Windows icon");
}
