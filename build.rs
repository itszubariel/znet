use std::path::{ Path, PathBuf };
use std::{ env, fs };

fn main() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let mut missing = false;
    for name in ["znet_frontend.js", "znet_frontend_bg.wasm"] {
        let source = Path::new("frontend/dist").join(name);
        println!("cargo:rerun-if-changed={}", source.display());
        let bytes = fs::read(&source).unwrap_or_default();
        missing |= bytes.is_empty();
        fs::write(out_dir.join(name), bytes).unwrap();
    }
    if missing {
        println!(
            "cargo:warning=frontend/dist is not built, so this binary will not include the dashboard"
        );
    }
}
