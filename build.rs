use std::env;

fn main() {
    println!("cargo:rerun-if-changed=assets/rustspace.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resources = winres::WindowsResource::new();
        resources.set_icon("assets/rustspace.ico");
        resources.set_language(0x0409);
        resources
            .compile()
            .expect("could not embed the RustSpace Windows application icon");
    }
}
