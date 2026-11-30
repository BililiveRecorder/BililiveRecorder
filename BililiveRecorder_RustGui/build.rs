//! 给 exe 嵌入图标和版本信息（资源管理器里能看到「文件说明 / 产品版本」）。
//!
//! gnu 工具链下 winresource 需要 windres，而 Rust 自带的 gnu 工具链并不包含它，
//! 所以这里先把常见的 MinGW 目录补进 PATH。

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    ensure_windres_in_path();

    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let numeric = numeric_version(&version);

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/app.ico");
    res.set("ProductName", "RS录播姬");
    res.set("FileDescription", "RS录播姬 - 哔哩哔哩直播录制工具");
    res.set("CompanyName", "RS录播姬");
    res.set("LegalCopyright", "BililiveRecorder contributors");
    res.set("OriginalFilename", "bililiverecorder-rustgui.exe");
    res.set("InternalName", "bililiverecorder-rustgui");
    res.set("ProductVersion", &version);
    res.set("FileVersion", &numeric);

    if let Err(e) = res.compile() {
        // 资源编译失败不应该挡住整个构建，只提醒一下
        println!("cargo:warning=嵌入图标/版本信息失败：{e}");
    }
}

/// "0.1.0" -> "0.1.0.0"，Windows 版本资源要求四段数字
fn numeric_version(v: &str) -> String {
    let mut parts: Vec<String> = v
        .split('.')
        .map(|p| {
            let digits: String = p.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() { "0".to_string() } else { digits }
        })
        .collect();
    while parts.len() < 4 {
        parts.push("0".into());
    }
    parts.truncate(4);
    parts.join(".")
}

fn ensure_windres_in_path() {
    if which("windres").is_some() {
        return;
    }
    let candidates = [
        r"C:\dev\mingw64\bin",
        r"C:\msys64\mingw64\bin",
        r"C:\msys64\ucrt64\bin",
        r"C:\ProgramData\mingw64\mingw64\bin",
        r"C:\Program Files\mingw64\bin",
    ];
    for dir in candidates {
        if Path::new(dir).join("windres.exe").is_file() {
            if let Ok(path) = std::env::var("PATH") {
                // 构建脚本是单线程的，改环境变量安全
                unsafe { std::env::set_var("PATH", format!("{dir};{path}")) };
            }
            return;
        }
    }
}

fn which(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let p = dir.join(format!("{name}.exe"));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}
