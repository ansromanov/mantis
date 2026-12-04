//! `scripts/aur-package.sh` writes the AUR package files for a release.
#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const X86: &str = "90aaec28c15e64e3a889336e866f13535df1eb1c7bfb914ba55d14ceab6fcb75";
const ARM: &str = "04b65bbe48f2db103c631d7447aaf6e61d44395106f1a9f104c281d5dbfce6ec";

fn run(version: &str, sums: &str, dir: &Path) -> Output {
    let sums_file = dir.join("SHA256SUMS");
    fs::write(&sums_file, sums).unwrap();
    Command::new("bash")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/aur-package.sh"))
        .arg(version)
        .arg(&sums_file)
        .arg(dir.join("out"))
        .output()
        .unwrap()
}

fn release_sums() -> String {
    format!(
        "{ARM}  mantis-linux-aarch64\n{X86}  mantis-linux-x86_64\n{}  mantis-macos-aarch64\n",
        "0".repeat(64)
    )
}

#[test]
fn writes_pkgbuild_and_srcinfo_for_the_release() {
    let dir = tempfile::tempdir().unwrap();
    let out = run("v1.2.3", &release_sums(), dir.path());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let pkgbuild = fs::read_to_string(dir.path().join("out/PKGBUILD")).unwrap();
    assert!(pkgbuild.contains("pkgname=mantis-bin\npkgver=1.2.3\npkgrel=1\n"));
    assert!(pkgbuild.contains(&format!("sha256sums_x86_64=('{X86}')")));
    assert!(pkgbuild.contains(&format!("sha256sums_aarch64=('{ARM}')")));
    assert!(pkgbuild.contains(
        "source_x86_64=(\"mantis-${pkgver}-x86_64::${url}/releases/download/v${pkgver}/mantis-linux-x86_64\")"
    ));

    let srcinfo = fs::read_to_string(dir.path().join("out/.SRCINFO")).unwrap();
    assert!(srcinfo.starts_with("pkgbase = mantis-bin\n"));
    assert!(srcinfo.contains("\tpkgver = 1.2.3\n"));
    assert!(srcinfo.contains(&format!("\tsha256sums_x86_64 = {X86}\n")));
    assert!(srcinfo.contains(&format!("\tsha256sums_aarch64 = {ARM}\n")));
    assert!(srcinfo.contains(
        "\tsource_aarch64 = mantis-1.2.3-aarch64::https://github.com/ansromanov/mantis/releases/download/v1.2.3/mantis-linux-aarch64\n"
    ));
    assert!(srcinfo.ends_with("\npkgname = mantis-bin\n"));
}

#[test]
fn the_pkgbuild_is_valid_bash() {
    let dir = tempfile::tempdir().unwrap();
    assert!(run("1.2.3", &release_sums(), dir.path()).status.success());
    let check = Command::new("bash")
        .arg("-n")
        .arg(dir.path().join("out/PKGBUILD"))
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
}

#[test]
fn a_missing_linux_checksum_fails_without_writing_a_package() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(
        "1.2.3",
        &format!("{X86}  mantis-linux-x86_64\n"),
        dir.path(),
    );
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("mantis-linux-aarch64"));
    assert!(!dir.path().join("out/PKGBUILD").exists());
}

#[test]
fn a_version_that_is_not_a_release_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let out = run("main", &release_sums(), dir.path());
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not a release version"));
}
