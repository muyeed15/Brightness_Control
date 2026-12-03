//! Build script for embedding the Windows executable icon resource.

fn main() {
    println!("cargo:rerun-if-changed=resources/Brightness Control.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("resources/Brightness Control.ico");
        if let Err(err) = res.compile_for(env!("CARGO_PKG_NAME")) {
            println!(
                "cargo:warning=Could not embed the Windows executable icon. The app window can still use the bundled icon: {err}"
            );
        }
    }
}
