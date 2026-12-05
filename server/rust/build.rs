// Build the C++ compute core and link it into the Rust server.
//
// The C++ side is compiled as a static archive and exposed through the plain C
// ABI declared in origin_core.h. Rust owns the HTTP surface and the process
// lifetime; C++ owns the pixel mathematics.
//
// Two units, two standards:
//
//   origin_core.cpp   the image-conditioned core (decompose, stylise, expand)
//                     and the stb decode/encode implementation. C++17.
//   gen2/*.cpp        the native 2D generation engine: sheet stack, field
//                     algebra, paint models, induction. C++20.
//
// `origin_generate` — the symbol the server calls for /api/generate and
// /api/animate — is defined by gen2_scene.cpp. The raymarching scene renderer
// that used to define it was removed in this generation; the C ABI did not
// change, so the server and the client did not either.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn run(cmd: &mut Command) {
    let status = cmd.status().unwrap_or_else(|e| panic!("failed to spawn {cmd:?}: {e}"));
    if !status.success() {
        panic!("command failed with {status}: {cmd:?}");
    }
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let cpp_dir = manifest.join("../cpp");
    let gen2_dir = cpp_dir.join("gen2");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    let core = cpp_dir.join("origin_core.cpp");
    println!("cargo:rerun-if-changed={}", core.display());
    println!("cargo:rerun-if-changed={}", cpp_dir.join("origin_core.h").display());
    println!("cargo:rerun-if-changed={}", gen2_dir.join("gen2.h").display());
    for name in ["gen2_field.cpp", "gen2_scene.cpp", "gen2_induce.cpp"] {
        println!("cargo:rerun-if-changed={}", gen2_dir.join(name).display());
    }

    let core_obj = out_dir.join("origin_core.o");
    run(Command::new("g++")
        .args(["-O3", "-std=c++17", "-fPIC", "-fno-exceptions", "-fno-rtti", "-pthread"])
        .arg("-I")
        .arg(&cpp_dir)
        .arg("-c")
        .arg(&core)
        .arg("-o")
        .arg(&core_obj));

    let mut objects = vec![core_obj];
    for name in ["gen2_field.cpp", "gen2_scene.cpp", "gen2_induce.cpp"] {
        let src = gen2_dir.join(name);
        let obj = out_dir.join(name.replace(".cpp", ".o"));
        run(Command::new("g++")
            .args(["-O3", "-std=c++20", "-fPIC", "-fno-exceptions", "-fno-rtti", "-pthread"])
            .arg("-I")
            .arg(&cpp_dir)
            .arg("-I")
            .arg(&gen2_dir)
            .arg("-c")
            .arg(&src)
            .arg("-o")
            .arg(&obj));
        objects.push(obj);
    }

    let lib = out_dir.join("liborigin_core.a");
    let _ = std::fs::remove_file(&lib);
    let mut ar = Command::new("ar");
    ar.arg("rcs").arg(&lib);
    for obj in &objects {
        ar.arg(obj);
    }
    run(&mut ar);

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=origin_core");
    println!("cargo:rustc-link-lib=dylib=stdc++");
}
