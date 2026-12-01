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

#[test]
fn invalid_stdin_reports_json_on_stderr() {
    use serde_json::Value;
    let out = Command::new(env!("CARGO_BIN_EXE_zocl"))
        .args(["items", "add", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(err["error"].as_str().unwrap().contains("item JSON"));
}

#[test]
fn reads_api_url_from_dotenv_and_reports_parent_on_failure() {
    use serde_json::Value;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".env"), "ZOTERO_API_URL=invalid\n").unwrap();
    let bin = env!("CARGO_BIN_EXE_zocl");
    let out = Command::new(bin)
        .current_dir(dir.path())
        .env_remove("ZOTERO_API_URL")
        .args(["items", "get", "PARENT23", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(err["error"].as_str().unwrap().contains("invalid API URL"));
    let out = Command::new(bin)
        .current_dir(dir.path())
        .env("ZOTERO_API_URL", "http://127.0.0.1:1/api/")
        .args([
            "attachments",
            "add",
            "PARENT23",
            "--url",
            "http://127.0.0.1:1/missing",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["parent_key"], "PARENT23");
    assert!(err["attachment_key"].is_null());
}

#[test]
fn plain_attachment_error_shows_resume_argument_when_child_key_is_known() {
    let out = Command::new(env!("CARGO_BIN_EXE_zocl"))
        .env("ZOTERO_API_URL", "http://127.0.0.1:1/api/")
        .args([
            "attachments",
            "add",
            "PARENT23",
            "--url",
            "https://example.org/paper.pdf",
            "--attachment-key",
            "CHILD234",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("could not attach PDF to PARENT23"));
    assert!(stderr.contains("retry with --attachment-key CHILD234"));
}
