// Builds the shared C helpers (TrueType font + image decode/fetch) for host-check.
use std::env;
use std::path::PathBuf;
use std::process::Command;

fn build_c(cc: &str, pkg: &PathBuf, out: &PathBuf, name: &str, extra: &[&str]) -> PathBuf {
    let src = pkg.join(format!("{}.c", name));
    let obj = out.join(format!("{}.o", name));
    let lib = out.join(format!("lib{}.a", name));
    let mut cmd = Command::new(cc);
    cmd.args(["-O2", "-std=c11", "-fno-strict-aliasing", "-pthread", "-I"])
        .arg(pkg);
    cmd.args(extra);
    let status = cmd
        .arg("-c")
        .arg(&src)
        .arg("-o")
        .arg(&obj)
        .status()
        .unwrap_or_else(|_| panic!("run C compiler for {}", name));
    assert!(status.success(), "{} compilation failed", name);
    let status = Command::new("ar")
        .arg("crs")
        .arg(&lib)
        .arg(&obj)
        .status()
        .expect("run ar");
    assert!(status.success(), "archiving lib{}.a failed", name);
    println!("cargo:rustc-link-lib=static={}", name);
    println!("cargo:rerun-if-changed={}", src.display());
    lib
}

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let repo = manifest.parent().expect("repo root").to_path_buf();
    let pkg = repo.join("pkg");
    let cc = env::var("CC").unwrap_or_else(|_| "cc".to_string());

    build_c(&cc, &pkg, &out, "nuvio_font", &[]);
    build_c(&cc, &pkg, &out, "nuvio_image", &[]);
    // WebP decoder (libwebp, decode files only).
    let webp = pkg.join("third_party/libwebp");
    let lib = out.join("libnuvio_webp.a");
    let _ = std::fs::remove_file(&lib);
    for sub in ["dec", "dsp", "utils"] {
        for e in std::fs::read_dir(webp.join("src").join(sub)).expect("libwebp") {
            let src = e.expect("entry").path();
            if src.extension().map_or(true, |x| x != "c") {
                continue;
            }
            let obj = out.join(format!("webp_{}_{}.o", sub, src.file_stem().unwrap().to_string_lossy()));
            let ok = Command::new(&cc).args(["-O2", "-I"]).arg(&webp).arg("-c").arg(&src).arg("-o").arg(&obj).status().expect("cc");
            assert!(ok.success(), "libwebp {:?}", src);
            assert!(Command::new("ar").arg("rcs").arg(&lib).arg(&obj).status().expect("ar").success());
        }
    }
    println!("cargo:rustc-link-lib=static=nuvio_webp");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rerun-if-changed={}", pkg.join("third_party/stb_truetype.h").display());
    println!("cargo:rerun-if-changed={}", pkg.join("third_party/stb_image.h").display());
    println!("cargo:rerun-if-changed={}", pkg.join("assets/inter_variable_ttf.h").display());
    println!("cargo:rerun-if-changed={}", pkg.join("nuvio_arabic.h").display());
}
