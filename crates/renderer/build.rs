use std::{env, path::PathBuf, process::Command};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root_dir = manifest_dir.join("../..");

    // Falls sie doch direkt im Root liegt, "assets/" hier weglassen:
    let shader_src = root_dir.join("assets/shader.slang");
    let shader_out = root_dir.join("assets/shader.spv");

    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={}", shader_src.display());

    let status = Command::new("slangc")
        .args([
            shader_src.to_str().unwrap(),
            "-target",
            "spirv",
            "-profile",
            "spirv_1_6",
            "-emit-spirv-directly",
            "-matrix-layout-column-major",
            "-o",
            shader_out.to_str().unwrap(),
        ])
        .status()
        .expect("slangc not found");

    assert!(
        status.success(),
        "Slang compiling failed for {:?}",
        shader_src
    );
}
