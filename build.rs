use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=public/icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let ico_src = PathBuf::from("public/icon.ico");
        let ico_dst = out_dir.join("icon.ico");
        let rc_path = out_dir.join("icon.rc");
        let res_path = out_dir.join("icon.res");

        if fs::copy(&ico_src, &ico_dst).is_ok() {
            let _ = fs::write(&rc_path, "1 ICON \"icon.ico\"\n");
            let status = Command::new("windres")
                .current_dir(&out_dir)
                .args(["icon.rc", "-O", "coff", "-o", "icon.res"])
                .status();

            if let Ok(s) = status {
                if s.success() && res_path.exists() {
                    println!("cargo:rustc-link-arg={}", res_path.display());
                }
            }
        }
    }
}
