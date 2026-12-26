use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=late.txt");
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_required().unwrap();
    late();
}

/// Most starts only hand their folder to a waiting window (src/standby/). The libraries they do not need for that took
/// 9 of the 19 ms such a start lasts, so those in late.txt are loaded by the first call of one of their functions.
fn late() {
    let text = fs::read_to_string("late.txt").unwrap();
    let libraries = text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(':'));
    let target = |what: &str| env::var(format!("CARGO_CFG_TARGET_{what}")).unwrap_or_default();
    if target("ENV") == "msvc" {
        for (dll, _) in libraries { println!("cargo:rustc-link-arg=/DELAYLOAD:{dll}"); }
        println!("cargo:rustc-link-arg=/IGNORE:4199"); // the test build uses only some of them
        println!("cargo:rustc-link-arg=delayimp.lib");
    } else if target("ENV") == "gnu" && target("ARCH") == "x86_64" {
        // GNU ld has no such switch: it takes the functions from the import libraries made here, which come before Rust's own
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
        println!("cargo:rustc-link-search=native={}", out.display());
        let mut any = false;
        for (i, (dll, functions)) in libraries.enumerate() {
            let (def, lib) = (out.join(format!("late{i}.def")), out.join(format!("liblate{i}.a")));
            fs::write(&def, format!("LIBRARY {dll}\nEXPORTS\n{}\n", functions.trim().replace(' ', "\n"))).unwrap();
            let made = Command::new("dlltool").args(["-m", "i386:x86-64", "-D", dll, "-d"]).arg(&def).arg("--output-delaylib").arg(&lib).status();
            // rustc needs the same dlltool; without it this library is loaded at the start as before
            if made.is_ok_and(|s| s.success()) {
                println!("cargo:rustc-link-lib=static:-bundle=late{i}");
                any = true;
            }
        }
        if any { println!("cargo:rustc-link-lib=dylib=delayimp"); } // the MinGW runtime's part of it
    }
}
