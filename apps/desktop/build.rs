//! Compile the same portrait material as the Metal and WebGL clients. Only
//! Rune's uniform bindings and output color conversion are platform-specific.
use naga::{ShaderStage, back::wgsl, front::glsl, valid};
use std::{env, fs, path::PathBuf};

fn main() {
    let path = "../web/public/materials/portrait.glsl";
    println!("cargo:rerun-if-changed={path}");
    let material = fs::read_to_string(path).expect("shared portrait shader");
    let source = format!("#version 450\n{material}\nvoid main() {{}}");
    let mut module = glsl::Frontend::default()
        .parse(&glsl::Options::from(ShaderStage::Fragment), &source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    module.entry_points.clear();
    let info = valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::empty())
        .validate(&module)
        .expect("validate portrait shader");
    let wgsl =
        wgsl::write_string(&module, &info, wgsl::WriterFlags::empty()).expect("emit portrait WGSL");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("portrait.wgsl"),
        wgsl,
    )
    .unwrap();
}
