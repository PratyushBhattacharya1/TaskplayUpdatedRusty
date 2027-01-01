//! Embeds the icons, the application manifest and version information into
//! `Taskplay.exe`. Does nothing when building for other platforms (for example
//! when running the unit tests on Linux).

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

#[allow(dead_code)]
mod resources {
    include!("src/resources.rs");
}

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=src/resources.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let assets = manifest_dir.join("assets");

    // rc.exe and windres both accept forward slashes, which avoids having to
    // escape backslashes inside the script's string literals.
    let path = |p: PathBuf| p.to_string_lossy().replace('\\', "/");

    let version = |name: &str| env::var(name).unwrap().parse::<u16>().unwrap();
    let (major, minor, patch) = (
        version("CARGO_PKG_VERSION_MAJOR"),
        version("CARGO_PKG_VERSION_MINOR"),
        version("CARGO_PKG_VERSION_PATCH"),
    );
    let version_text = env::var("CARGO_PKG_VERSION").unwrap();

    // The script is UTF-8. rc.exe would read it in the system's code page.
    let mut rc = String::from("#pragma code_page(65001)\n");
    for (id, file) in resources::ICON_FILES {
        writeln!(rc, "{id} ICON \"{}\"", path(assets.join("icons").join(file))).unwrap();
    }
    // 24 = RT_MANIFEST, 1 = CREATEPROCESS_MANIFEST_RESOURCE_ID
    writeln!(rc, "1 24 \"{}\"", path(assets.join("Taskplay.exe.manifest"))).unwrap();
    write!(
        rc,
        r#"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3F
FILEFLAGS 0x0
FILEOS 0x40004
FILETYPE 0x1
FILESUBTYPE 0x0
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "Taskplay"
            VALUE "FileVersion", "{version_text}"
            VALUE "InternalName", "Taskplay"
            VALUE "LegalCopyright", "GPL-3.0"
            VALUE "OriginalFilename", "Taskplay.exe"
            VALUE "ProductName", "Taskplay Updated"
            VALUE "ProductVersion", "{version_text}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    )
    .unwrap();

    let rc_path = out_dir.join("taskplay.rc");
    fs::write(&rc_path, rc).unwrap();
    embed_resource::compile(&rc_path, embed_resource::NONE).manifest_required().unwrap();
}
