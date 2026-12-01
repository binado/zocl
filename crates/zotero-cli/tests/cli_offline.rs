use std::process::Command;

#[test]
fn help() {
    let output = Command::new(env!("CARGO_BIN_EXE_zocl"))
        .arg("--help")
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    insta::assert_snapshot!(String::from_utf8(output.stdout).unwrap());
}

#[test]
fn version() {
    let output = Command::new(env!("CARGO_BIN_EXE_zocl"))
        .arg("--version")
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        concat!("zocl ", env!("CARGO_PKG_VERSION"), "\n")
    );
}
