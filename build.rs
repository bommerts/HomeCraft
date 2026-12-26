use std::{env, path::PathBuf, process::Command};
#[path = "tools/resources.rs"]
mod resources;

fn main() {
    assert_eq!(env::var("TARGET").unwrap(), "x86_64-pc-windows-msvc");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    resources::build(&out);
    println!("cargo:rerun-if-changed=build.rs");
    for lib in "comdlg32 msimg32 opengl32 glu32 ole32 shell32 shlwapi crypt32 windowscodecs d2d1 xmllite comctl32 mfplat mfreadwrite mfuuid dwmapi uxtheme user32 gdi32 advapi32 uuid oleaut32 legacy_stdio_definitions".split_whitespace() {
        println!("cargo:rustc-link-lib={lib}");
    }
    println!(
        "cargo:rustc-link-arg-bins={}",
        out.join("resources.res").display()
    );
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
    println!("cargo:rustc-link-arg-bin=homecraft=/ENTRY:wWinMainCRTStartup");
    if env::var_os("CARGO_FEATURE_REGRESSION").is_some() {
        for entry in std::fs::read_dir("native").unwrap().flatten() {
            if entry.path().extension().is_some_and(|e| e == "h") {
                println!("cargo:rerun-if-changed={}", entry.path().display());
            }
        }
        for (target, test) in [("shell_tests", "shell_tests"), ("house_tests", "tests")] {
            let source = format!("native/{test}.c");
            println!("cargo:rerun-if-changed={source}");
            let obj = out.join(format!("{target}.obj"));
            let status = Command::new("cl.exe")
                .args([
                    "/nologo",
                    "/c",
                    "/std:c17",
                    "/TC",
                    "/W4",
                    "/WX",
                    "/O2",
                    "/MT",
                    "/utf-8",
                    "/DUNICODE",
                    "/D_UNICODE",
                    "/DWIN32_LEAN_AND_MEAN",
                    "/DNOMINMAX",
                    "/D_CRT_SECURE_NO_WARNINGS",
                    "/D_WIN32_WINNT=0x0A00",
                ])
                .arg(format!("/Fo{}", obj.display()))
                .arg(source)
                .status()
                .expect("MSVC is needed for the test harness");
            assert!(status.success());
            println!("cargo:rustc-link-arg-bin={target}={}", obj.display());
            println!("cargo:rustc-link-arg-bin={target}=/ENTRY:mainCRTStartup");
        }
    }
}
