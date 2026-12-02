use std::io::Write;
use std::net::TcpListener;
use std::process::{Command as Process, Output, Stdio};
use std::thread;
use std::time::Duration;

use serde_json::Value;
use tiny_http::{Header, Request, Response, Server};

/// The binary with Zotero settings removed, so tests never see the developer's own.
struct Command;

impl Command {
    fn without_zotero_env(bin: &str) -> Process {
        let mut command = Process::new(bin);
        command
            .env_remove("ZOTERO_API_URL")
            .env_remove("ZOTERO_API_KEY");
        command
    }
}

#[test]
fn help() {
    let output = Command::without_zotero_env(env!("CARGO_BIN_EXE_zocl"))
        .arg("--help")
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    insta::assert_snapshot!(String::from_utf8(output.stdout).unwrap());
}

#[test]
fn version() {
    let output = Command::without_zotero_env(env!("CARGO_BIN_EXE_zocl"))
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
    let out = Command::without_zotero_env(env!("CARGO_BIN_EXE_zocl"))
        .args(["items", "add", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(err["error"].as_str().unwrap().contains("item JSON"));
}

const BIN: &str = env!("CARGO_BIN_EXE_zocl");
const PDF: &[u8] = b"%PDF-1.4\nexample\n%%EOF";

/// An address nothing listens on.
fn closed_api_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    format!("http://{}/api/", listener.local_addr().unwrap())
}

fn run(args: &[&str], envs: &[(&str, &str)], stdin: &str) -> Output {
    let mut child = Command::without_zotero_env(BIN)
        .envs(envs.iter().copied())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

/// Serve `handle` for each request until it has been called `count` times.
fn serve(
    count: usize,
    handle: impl Fn(Request) + Send + 'static,
) -> (String, thread::JoinHandle<()>) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.server_addr());
    let worker = thread::spawn(move || {
        for _ in 0..count {
            handle(
                server
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap()
                    .expect("expected another request"),
            );
        }
    });
    (base, worker)
}

fn header(request: &Request, name: &'static str) -> Option<String> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.to_string())
}

fn zotero_root(request: Request) {
    request
        .respond(
            Response::from_string("Zotero")
                .with_header(Header::from_bytes("Zotero-Server-ID", "test-db").unwrap()),
        )
        .unwrap();
}

#[test]
fn items_add_reads_stdin_and_uses_api_key_from_the_environment() {
    let (base, worker) = serve(2, |req| match req.url() {
        "/api/" => zotero_root(req),
        "/api/users/0/items" => {
            assert_eq!(header(&req, "Zotero-API-Key").as_deref(), Some("env-key"));
            req.respond(Response::from_string(
                r#"{"successful":{"0":{"key":"ABCD2345"}}}"#,
            ))
            .unwrap();
        }
        other => panic!("unexpected request {other}"),
    });
    let api = format!("{base}/api/");
    let envs = [
        ("ZOTERO_API_URL", api.as_str()),
        ("ZOTERO_API_KEY", "env-key"),
    ];
    let out = run(
        &["items", "add"],
        &envs,
        r#"{"itemType":"note","note":"hi"}"#,
    );
    worker.join().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "ABCD2345\n");
}

#[test]
fn items_get_and_search_print_results() {
    let (base, worker) = serve(3, |req| {
        let body = match req.url() {
            "/api/users/0/items/ABCD2345" => {
                r#"{"key":"ABCD2345","version":3,"data":{"title":"Attention"}}"#
            }
            "/api/users/0/items/top?q=attention&limit=2" => {
                r#"[{"key":"ABCD2345","version":3,"data":{"title":"Attention"}},{"key":"WXYZ2345","version":1,"data":{}}]"#
            }
            other => panic!("unexpected request {other}"),
        };
        req.respond(Response::from_string(body)).unwrap();
    });
    let api = format!("{base}/api/");
    let envs = [("ZOTERO_API_URL", api.as_str())];
    let out = run(&["items", "get", "ABCD2345"], &envs, "");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "ABCD2345\tAttention\n"
    );
    let out = run(&["items", "search", "attention", "--limit", "2"], &envs, "");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "ABCD2345\tAttention\nWXYZ2345\t\n"
    );
    let out = run(&["items", "get", "ABCD2345", "--json"], &envs, "");
    worker.join().unwrap();
    let item: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(item["data"]["title"], "Attention");
}

#[test]
fn attachments_add_with_attachment_key_resumes_the_existing_child() {
    let (base, worker) = serve(2, |req| match req.url() {
        "/api/users/0/items/CHILD234" => {
            let host = header(&req, "Host").unwrap();
            let data = serde_json::json!({"key":"CHILD234","version":2,"data":{
                "itemType":"attachment","parentItem":"PARENT23","linkMode":"imported_url",
                "url":format!("http://{host}/paper.pdf"),
                "md5":format!("{:x}", md5::compute(PDF))}});
            req.respond(Response::from_string(data.to_string()))
                .unwrap();
        }
        "/paper.pdf" => req.respond(Response::from_data(PDF)).unwrap(),
        other => panic!("unexpected request {other}"),
    });
    let api = format!("{base}/api/");
    let url = format!("{base}/paper.pdf");
    let out = run(
        &[
            "attachments",
            "add",
            "PARENT23",
            "--url",
            &url,
            "--attachment-key",
            "CHILD234",
        ],
        &[("ZOTERO_API_URL", api.as_str())],
        "",
    );
    worker.join().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "CHILD234\n");
}

#[test]
fn dotenv_supplies_the_api_url() {
    let (base, worker) = serve(1, |req| {
        req.respond(Response::from_string(
            r#"{"key":"ABCD2345","version":1,"data":{"title":"From dotenv"}}"#,
        ))
        .unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(".env"),
        format!("ZOTERO_API_URL={base}/api/\n"),
    )
    .unwrap();
    let out = Command::without_zotero_env(BIN)
        .current_dir(dir.path())
        .args(["items", "get", "ABCD2345"])
        .output()
        .unwrap();
    worker.join().unwrap();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "ABCD2345\tFrom dotenv\n"
    );
}

#[test]
fn malformed_dotenv_and_invalid_url_fail_clearly() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".env"), "ZOTERO_API_URL=invalid\n").unwrap();
    let out = Command::without_zotero_env(BIN)
        .current_dir(dir.path())
        .args(["items", "get", "ABCD2345", "--json"])
        .output()
        .unwrap();
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(
        err["error"]
            .as_str()
            .unwrap()
            .contains("invalid API URL `invalid`")
    );

    std::fs::write(dir.path().join(".env"), "not a valid line\n").unwrap();
    let out = Command::without_zotero_env(BIN)
        .current_dir(dir.path())
        .args(["items", "get", "ABCD2345"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .starts_with("could not load .env: ")
    );
}

#[test]
fn malformed_keys_are_usage_errors() {
    let out = run(&["items", "get", "../x"], &[], "");
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn exit_codes_distinguish_unreachable_zotero_and_zotero_errors() {
    let api = closed_api_url();
    let out = run(
        &["items", "get", "ABCD2345"],
        &[("ZOTERO_API_URL", api.as_str())],
        "",
    );
    assert_eq!(out.status.code(), Some(3));

    let (base, worker) = serve(1, |req| {
        req.respond(Response::from_string("Not found").with_status_code(404))
            .unwrap();
    });
    let api = format!("{base}/api/");
    let out = run(
        &["items", "get", "ABCD2345"],
        &[("ZOTERO_API_URL", api.as_str())],
        "",
    );
    worker.join().unwrap();
    assert_eq!(out.status.code(), Some(4));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("could not get item ABCD2345"));
    assert!(stderr.contains("HTTP 404"));
}

#[test]
fn attachment_failure_before_the_child_exists_reports_parent_only_in_json() {
    let (base, worker) = serve(1, |req| {
        req.respond(Response::from_string("<html>log in</html>"))
            .unwrap();
    });
    let api = format!("{base}/api/");
    let url = format!("{base}/paper.pdf");
    let out = run(
        &["attachments", "add", "PARENT23", "--url", &url, "--json"],
        &[("ZOTERO_API_URL", api.as_str())],
        "",
    );
    worker.join().unwrap();
    assert!(out.stdout.is_empty());
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["parent_key"], "PARENT23");
    assert!(err["attachment_key"].is_null());
    assert!(
        err["error"]
            .as_str()
            .unwrap()
            .contains("did not return a PDF")
    );
}

#[test]
fn plain_attachment_error_shows_resume_argument_when_child_key_is_known() {
    let api = closed_api_url();
    let out = run(
        &[
            "attachments",
            "add",
            "PARENT23",
            "--url",
            "https://example.org/paper.pdf",
            "--attachment-key",
            "CHILD234",
        ],
        &[("ZOTERO_API_URL", api.as_str())],
        "",
    );
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr
            .contains("could not attach PDF to PARENT23 (attachment record CHILD234 was created)")
    );
    assert!(stderr.contains("retry with --attachment-key CHILD234"));
}

#[test]
fn plain_error_without_a_child_key_has_no_resume_hint() {
    let api = closed_api_url();
    let out = run(
        &[
            "attachments",
            "add",
            "PARENT23",
            "--url",
            "http://127.0.0.1:1/x.pdf",
        ],
        &[("ZOTERO_API_URL", api.as_str())],
        "",
    );
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("could not attach PDF to PARENT23"));
    assert!(!stderr.contains("--attachment-key"));
}
