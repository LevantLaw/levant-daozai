//! 把岛仔图标作为 RT_GROUP_ICON #1 编进 exe，供 LoadImageW(hInst, 1, ...) 取用。
//! 不引入额外依赖：直接调用 Windows SDK 的 rc.exe，把 .res 交给链接器。

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn find_rc() -> Option<PathBuf> {
    let roots = [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ];
    let mut found: Vec<PathBuf> = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else { continue };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let rc = dir.join("x64").join("rc.exe");
            if rc.exists() {
                found.push(rc);
            }
        }
    }
    found.sort();
    found.pop()
}

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/daozai.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe 未找到，跳过图标与版本资源");
        return;
    };
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let version_rc = out_dir.join("version.rc");
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    if let Err(error) = fs::write(&version_rc, version_resource(&version)) {
        println!("cargo:warning=无法生成版本资源：{error}");
        return;
    }
    for (source, name) in [(PathBuf::from("app.rc"), "icon.res"), (version_rc, "version.res")] {
        let out = out_dir.join(name);
        let status = Command::new(&rc)
            .arg("/nologo")
            .arg("/fo")
            .arg(&out)
            .arg(&source)
            .status();
        if !status.map(|s| s.success()).unwrap_or(false) {
            println!("cargo:warning=rc.exe 编译 {} 失败", source.display());
            return;
        }
        println!("cargo:rustc-link-arg={}", out.display());
    }
}

/// 把 `major.minor.patch` 写成 VERSIONINFO；预发布后缀只保留在字符串里。
fn version_resource(version: &str) -> String {
    let numeric = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = numeric.split('.');
    let mut number = || parts.next().and_then(|part| part.parse::<u16>().ok())
        .expect("Cargo.toml 版本号格式应为 major.minor.patch");
    let (major, minor, patch) = (number(), number(), number());
    format!(r#"#pragma code_page(65001)
1 VERSIONINFO
 FILEVERSION {major},{minor},{patch},0
 PRODUCTVERSION {major},{minor},{patch},0
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x0L
 FILEOS 0x40004L
 FILETYPE 0x1L
 FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "080404b0"
        BEGIN
            VALUE "FileDescription", "岛仔"
            VALUE "InternalName", "Daozai"
            VALUE "OriginalFilename", "daozai.exe"
            VALUE "ProductName", "岛仔 Daozai"
            VALUE "ProductVersion", "{version}"
            VALUE "FileVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0804, 1200
    END
END
"#)
}
