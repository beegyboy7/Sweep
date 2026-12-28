use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=sweep.ico");

    if cfg!(target_os = "windows") {
        let mut res = winres::WindowsResource::new();
        res.set_icon("sweep.ico");
        res.set("FileDescription", "Sweep");
        res.set("ProductName", "Sweep");
        res.compile().expect("failed to embed icon");

        // winres wraps the compiled resource in a static library, which the GNU
        // linker drops because nothing references a symbol inside it. Pass the
        // compiled resource object directly to the linker instead.
        if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            let obj = PathBuf::from(env::var("OUT_DIR").unwrap()).join("resource.o");
            println!("cargo:rustc-link-arg={}", obj.display());
        }
    }
}
