// Keep icon and version resources optional for machines with only the Rust
// toolchain installed. The window also supplies the runtime icon via winit.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/rain.ico");
    println!("cargo:rerun-if-changed=assets/rain.rc");
    println!("cargo:rerun-if-env-changed=RAINY_NIGHT_CPP");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let file = out.join(if msvc { "rain.res" } else { "rain.o" });
    let result = if msvc {
        Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&file)
            .arg("assets/rain.rc")
            .status()
    } else {
        let mut res = Command::new("windres");
        if let Ok(cpp) = env::var("RAINY_NIGHT_CPP") {
            res.arg(format!("--preprocessor={cpp}"));
        }
        res.args(["-J", "rc", "-O", "coff", "-i", "assets/rain.rc", "-o"])
            .arg(&file)
            .status()
    };
    if result.is_ok_and(|s| s.success()) {
        println!("cargo:rustc-link-arg-bin=RainyNight={}", file.display());
    } else {
        println!("cargo:warning=No Windows resource compiler. Using just the in-app icon.");
    }
}
