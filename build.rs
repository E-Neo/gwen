use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn expected_wasm_bindgen_version() -> Option<String> {
    let lock = fs::read_to_string("Cargo.lock").ok()?;
    let mut lines = lock.lines();
    while let Some(line) = lines.next() {
        if line == "name = \"wasm-bindgen\"" {
            for next in lines.by_ref() {
                if let Some(version) = next.strip_prefix("version = \"") {
                    return Some(version.trim_end_matches('"').to_string());
                }
            }
        }
    }
    None
}

fn run(command: &mut Command, description: &str) {
    let status = command
        .status()
        .unwrap_or_else(|error| panic!("failed to run {description}: {error}"));
    if !status.success() {
        panic!("{description} failed with {status}");
    }
}

fn main() {
    for path in [
        "build.rs",
        "Cargo.toml",
        "Cargo.lock",
        "crates/gwen-web",
        "crates/gwen-editor-core",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }

    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let web_dir = out_dir.join("web");
    fs::create_dir_all(&web_dir).expect("cannot create generated web asset directory");

    let wasm_target_dir = out_dir.join("wasm-target");
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let manifest = manifest_dir.join("Cargo.toml");
    run(
        Command::new(cargo)
            .arg("build")
            .arg("--locked")
            .arg("--manifest-path")
            .arg(&manifest)
            .arg("--package")
            .arg("gwen-web")
            .arg("--lib")
            .arg("--target")
            .arg("wasm32-unknown-unknown")
            .arg("--release")
            .arg("--target-dir")
            .arg(&wasm_target_dir)
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("CARGO_BUILD_TARGET")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .env_remove("RUSTFLAGS"),
        "cargo build for gwen-web (install the wasm32-unknown-unknown target with `rustup target add wasm32-unknown-unknown`)",
    );

    let wasm_bindgen = env::var_os("WASM_BINDGEN").unwrap_or_else(|| "wasm-bindgen".into());
    let version_output = Command::new(&wasm_bindgen)
        .arg("--version")
        .output()
        .unwrap_or_else(|error| {
            panic!(
                "failed to run wasm-bindgen: {error}\ninstall it with `cargo install wasm-bindgen-cli --version {} --locked`",
                expected_wasm_bindgen_version().as_deref().unwrap_or("0.2.130")
            )
        });
    let version = String::from_utf8_lossy(&version_output.stdout)
        .trim()
        .to_string();
    if !version_output.status.success() {
        panic!("wasm-bindgen --version failed: {version}");
    }
    if let Some(expected) = expected_wasm_bindgen_version()
        && version != format!("wasm-bindgen {expected}")
    {
        panic!(
            "wasm-bindgen CLI version mismatch: found `{version}`, expected `wasm-bindgen {expected}`\ninstall the matching CLI with `cargo install wasm-bindgen-cli --version {expected} --locked`"
        );
    }

    let raw_wasm = wasm_target_dir
        .join("wasm32-unknown-unknown")
        .join("release")
        .join("gwen_web.wasm");
    run(
        Command::new(&wasm_bindgen)
            .arg("--target")
            .arg("web")
            .arg("--no-typescript")
            .arg("--out-dir")
            .arg(&web_dir)
            .arg("--out-name")
            .arg("gwen_web")
            .arg(&raw_wasm),
        "wasm-bindgen for gwen-web",
    );

    // The bindgen output is generated code; keep the static page and stylesheet
    // beside it so `src/editor/server.rs` embeds one self-contained directory.
    for file in ["index.html", "style.css"] {
        let from = manifest_dir.join("crates").join("gwen-web").join(file);
        let to = web_dir.join(file);
        fs::copy(&from, &to).unwrap_or_else(|error| {
            panic!(
                "cannot copy {} to {}: {error}",
                from.display(),
                to.display()
            )
        });
    }
}
