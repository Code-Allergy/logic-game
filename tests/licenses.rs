//! Every build of the game ships the same licences: the desktop packages
//! (`scripts/stage-release.sh`), the web release archive and the web site
//! (`.github/workflows/release.yml`, `deploy-page.yaml`) all copy them
//! with `scripts/copy-licenses.sh`, which fails when THIRD-PARTY.txt names
//! a `licenses/` file it did not copy (NuttX's, which the riscv-os
//! workspace's ROM needs, among them).
//!
//! Unix only: the script is a shell script, as the release jobs run it.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn every_licence_third_party_names_is_copied() {
    let dest = std::env::temp_dir().join(format!("gq-licenses-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dest);
    let out = Command::new("bash")
        .arg(root().join("scripts/copy-licenses.sh"))
        .arg(&dest)
        .output()
        .expect("bash runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let third = std::fs::read_to_string(root().join("THIRD-PARTY.txt")).unwrap();
    for name in [
        "NuttX-LICENSE.txt",
        "NuttX-NOTICE.txt",
        "NuttX-apps-NOTICE.txt",
    ] {
        assert!(third.contains(&format!("licenses/{name}")), "{name}");
        assert!(dest.join(name).is_file(), "{name} copied");
    }
    assert!(dest.join("THIRD-PARTY.txt").is_file());
    std::fs::remove_dir_all(&dest).unwrap();
}

#[test]
fn every_release_path_copies_them_with_the_script() {
    for (file, call) in [
        (
            "scripts/stage-release.sh",
            "scripts/copy-licenses.sh\" \"$dest/licenses\"",
        ),
        (
            ".github/workflows/release.yml",
            "scripts/copy-licenses.sh dist/licenses CRATE-LICENSES.txt",
        ),
        // The site gets the crates' licences too.
        (
            ".github/workflows/deploy-page.yaml",
            "scripts/copy-licenses.sh dist/licenses CRATE-LICENSES.txt",
        ),
    ] {
        let text = std::fs::read_to_string(root().join(file)).unwrap();
        assert!(text.contains(call), "{file} does not run `{call}`");
    }
}
