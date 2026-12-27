fn main() {
    println!(
        "cargo:rustc-env=COPPERFOLD_TARGET={}",
        std::env::var("TARGET").unwrap()
    );
    println!("cargo:rustc-check-cfg=cfg(update_fixture)");
    println!("cargo:rerun-if-env-changed=COPPERFOLD_TEST_FEED");
    if let Ok(path) = std::env::var("COPPERFOLD_TEST_FEED") {
        assert_eq!(
            std::env::var("PROFILE").unwrap(),
            "debug",
            "Disposable fixtures require a debug build"
        );
        assert!(
            std::path::Path::new(&std::env::var_os("OUT_DIR").unwrap())
                .ancestors()
                .nth(3)
                .is_some_and(|p| p.ends_with("update-fixture")),
            "Use the isolated update-fixture profile"
        );
        println!("cargo:rustc-cfg=update_fixture");
        println!("cargo:rerun-if-changed={path}/public.hex");
        println!("cargo:rerun-if-env-changed=COPPERFOLD_TEST_VERSION");
    }
    println!("cargo:rerun-if-changed=copperfold.rc");
    println!("cargo:rerun-if-changed=assets/icons/copperfold.ico");
    embed_resource::compile_for("copperfold.rc", ["copperfold"], embed_resource::NONE)
        .manifest_optional()
        .expect("could not compile the Copperfold Windows icon");
}
