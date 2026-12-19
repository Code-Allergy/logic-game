use std::env;
use std::path::Path;

/// The game's icon, drawn in code (only `std`; see the module's docs).
#[path = "src/icon.rs"]
#[allow(dead_code)]
mod icon;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/icon.rs");
    println!("cargo::rerun-if-env-changed=GATEQUEST_VERSION");
    let target = env::var("TARGET").unwrap();
    // The simulator's wasm JIT (logi-sim feature `jit` on wasm32) puts the
    // functions it generates in the module's function table, which must be
    // able to grow (otherwise the interpreter runs).
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo::rustc-link-arg-bins=--growable-table");
        println!("cargo::rustc-link-arg-examples=--growable-table");
    }
    if target.contains("windows") {
        windows_resources();
    }
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        dev_builtin_workspaces();
    }
}

/// The console workspaces (`NATIVE_BUILTINS` in src/editor/workspace.rs)
/// copied into `OUT_DIR/workspaces/<name>/manifest.json`, laid out as
/// `scripts/stage-release.sh` stages them, so that a plain `cargo run` or
/// `cargo build` lists them too (`builtin_workspaces_dir` falls back to this
/// folder when nothing was staged). A file that is not a workspace manifest
/// (a Git LFS pointer, say) is skipped with a warning, as a release refuses it.
fn dev_builtin_workspaces() {
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("workspaces");
    for name in ["nes", "gb", "riscv", "riscv-os"] {
        let manifest = Path::new(name).join("workspace/manifest.json");
        println!("cargo::rerun-if-changed={}", manifest.display());
        let Ok(text) = std::fs::read(&manifest) else {
            println!("cargo::warning={} is missing", manifest.display());
            continue;
        };
        let start = &text[..text.len().min(200)];
        if !String::from_utf8_lossy(start).contains("\"gatequest-workspace\"") {
            println!(
                "cargo::warning={} is not a workspace manifest",
                manifest.display()
            );
            continue;
        }
        let folder = out.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("manifest.json"), text).unwrap();
    }
}

/// On Windows the executable carries the game's icon (Explorer, the
/// taskbar, shortcuts) and its name and version (the file's Properties),
/// written here as a resource script beside an `.ico` drawn by
/// [`icon::ico`].
fn windows_resources() {
    let out = env::var("OUT_DIR").unwrap();
    let out = Path::new(&out);
    let ico = out.join("gatequest.ico");
    std::fs::write(&ico, icon::ico()).unwrap();
    // As `GAME_VERSION` (src/lib.rs): the release's, else the package's.
    let version = env::var("GATEQUEST_VERSION")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").unwrap());
    let numbers: Vec<u16> = version
        .split(['.', '-', '+'])
        .take(3)
        .map(|n| n.parse().unwrap_or(0))
        .collect();
    let (major, minor, patch) = (
        numbers.first().copied().unwrap_or(0),
        numbers.get(1).copied().unwrap_or(0),
        numbers.get(2).copied().unwrap_or(0),
    );
    // Forward slashes: a backslash starts an escape in a resource string.
    let ico_path = ico.display().to_string().replace('\\', "/");
    let rc = format!(
        r#"1 ICON "{ico_path}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "GateQuest"
      VALUE "ProductName", "GateQuest"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "gate_quest.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let rc_path = out.join("gatequest.rc");
    std::fs::write(&rc_path, rc).unwrap();
    // The icon is cosmetic: skip it when no resource compiler is
    // installed, but fail the build if one is there and fails.
    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
