// Build the C++ compute core and link it into the Rust server.
//
// The C++ side is compiled as a static archive and exposed through the plain C
// ABI declared in origin_core.h. Rust owns the HTTP surface and the process
// lifetime; C++ owns the pixel mathematics.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn run(cmd: &mut Command) {
    let status = cmd.status().unwrap_or_else(|e| panic!("failed to spawn {:?}: {e}", cmd));
    if !status.success() {
        panic!("command failed with {status}: {cmd:?}");
    }
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let cpp_dir = manifest.join("../cpp");
    let src = cpp_dir.join("origin_core.cpp");
    let src_scene = cpp_dir.join("origin_scene.cpp");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    println!("cargo:rerun-if-changed={}", src.display());
    println!("cargo:rerun-if-changed={}", src_scene.display());
    println!("cargo:rerun-if-changed={}", cpp_dir.join("origin_core.h").display());

    let obj = out_dir.join("origin_core.o");
    let obj_scene = out_dir.join("origin_scene.o");
    let lib = out_dir.join("liborigin_core.a");

    for (src_file, obj_file) in [(&src, &obj), (&src_scene, &obj_scene)] {
        run(Command::new("g++")
            .arg("-O3")
            .arg("-std=c++17")
            .arg("-fPIC")
            .arg("-fno-exceptions")
            .arg("-fno-rtti")
            .arg("-pthread")
            .arg("-I")
            .arg(&cpp_dir)
            .arg("-c")
            .arg(src_file)
            .arg("-o")
            .arg(obj_file));
    }

    let _ = std::fs::remove_file(&lib);
    run(Command::new("ar").arg("rcs").arg(&lib).arg(&obj).arg(&obj_scene));

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=origin_core");
    println!("cargo:rustc-link-lib=dylib=stdc++");
}
