use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use tiny_http::{Header, Request, Response, Server};
use zotero_client::{Client, Error, NewItem};

const PDF: &[u8] = b"%PDF-1.4\nexample\n%%EOF";
const CHILD: &str = include_str!("fixtures/created_attachment.json");

fn next(server: &Server, method: &str, path: &str) -> Request {
    let request = server
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
    assert_eq!(request.method().as_str(), method);
    assert_eq!(request.url(), path);
    request
}

fn header<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

fn body(request: &mut Request) -> Vec<u8> {
    let mut data = Vec::new();
    request.as_reader().read_to_end(&mut data).unwrap();
    data
}

fn root(server: &Server) {
    let req = next(server, "GET", "/api/");
    req.respond(
        Response::from_string("Zotero")
            .with_header(Header::from_bytes("Zotero-Server-ID", "test-db").unwrap()),
    )
    .unwrap();
}

fn authorize(server: &Server, key: &str, remember: bool) {
    let mut req = next(server, "POST", "/api/local/authorize");
    assert_eq!(header(&req, "Zotero-Server-ID"), Some("test-db"));
    assert_eq!(
        serde_json::from_slice::<Value>(&body(&mut req)).unwrap(),
        json!({"appName":"zocl"})
    );
    req.respond(Response::from_string(
        json!({"key":key,"remember":remember}).to_string(),
    ))
    .unwrap();
}

#[test]
fn creates_item_after_expired_key_and_reports_per_item_failures() {
    let server = Server::http("127.0.0.1:0").unwrap();
    let mut client = Client::new(
        &format!("http://{}/api", server.server_addr()),
        Some("expired".into()),
    )
    .unwrap();
    let draft: NewItem = serde_json::from_value(
        json!({"itemType":"preprint","title":"Example","abstractNote":"Summary"}),
    )
    .unwrap();
    let worker = thread::spawn(move || {
        root(&server);
        let req = next(&server, "POST", "/api/users/0/items");
        assert_eq!(header(&req, "Zotero-API-Key"), Some("expired"));
        let token = header(&req, "Zotero-Write-Token").unwrap().to_string();
        req.respond(Response::from_string("expired").with_status_code(401))
            .unwrap();
        authorize(&server, "once", false);
        let mut req = next(&server, "POST", "/api/users/0/items");
        assert_eq!(header(&req, "Zotero-Server-ID"), Some("test-db"));
        assert_eq!(header(&req, "Zotero-API-Key"), Some("once"));
        assert_eq!(header(&req, "Zotero-Write-Token"), Some(token.as_str()));
        assert_eq!(
            serde_json::from_slice::<Value>(&body(&mut req)).unwrap(),
            json!([{"itemType":"preprint","title":"Example","abstractNote":"Summary"}])
        );
        req.respond(Response::from_string(r#"{"success":{"0":"PARENT23"}}"#))
            .unwrap();
        authorize(&server, "next", true);
        let req = next(&server, "POST", "/api/users/0/items");
        assert_eq!(header(&req, "Zotero-API-Key"), Some("next"));
        req.respond(Response::from_string(
            r#"{"failed":{"0":{"code":400,"message":"unknown field"}}}"#,
        ))
        .unwrap();
    });
    assert_eq!(client.create_item(&draft).unwrap().key, "PARENT23");
    assert!(
        matches!(client.create_item(&draft), Err(Error::ItemRejected(msg)) if msg == "unknown field")
    );
    worker.join().unwrap();
}

#[test]
fn failed_registration_can_resume_on_same_child() {
    let server = Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.server_addr());
    let pdf_url = format!("{base}/paper.pdf");
    let mut client = Client::new(&format!("{base}/api/"), Some("local-key".into())).unwrap();
    let worker = thread::spawn(move || {
        for attempt in 0..2 {
            if attempt == 1 {
                let req = next(&server, "GET", "/api/users/0/items/CHILD234");
                req.respond(Response::from_string(json!({"key":"CHILD234","version":2,"data":{
                    "itemType":"attachment","parentItem":"PARENT23","linkMode":"imported_url","url":format!("{base}/paper.pdf")
                }}).to_string())).unwrap();
            }
            let req = next(&server, "GET", "/paper.pdf");
            assert_eq!(header(&req, "Zotero-API-Key"), None);
            req.respond(Response::from_data(PDF)).unwrap();
            if attempt == 0 {
                root(&server);
                let mut req = next(&server, "POST", "/api/users/0/items");
                let items: Value = serde_json::from_slice(&body(&mut req)).unwrap();
                assert_eq!(items[0]["parentItem"], "PARENT23");
                assert!(items[0].get("filename").is_none());
                assert_eq!(items[0]["linkMode"], "imported_url");
                req.respond(Response::from_string(CHILD)).unwrap();
            }
            let mut req = next(&server, "POST", "/api/users/0/items/CHILD234/file");
            assert_eq!(header(&req, "If-None-Match"), Some("*"));
            let params = String::from_utf8(body(&mut req)).unwrap();
            assert!(params.contains(&format!("md5={:x}", md5::compute(PDF))));
            assert!(params.contains(&format!("filesize={}", PDF.len())));
            req.respond(Response::from_string(
                json!({"url":format!("{base}/api/local/uploads/test"),
                "contentType":"application/pdf","uploadKey":"test","prefix":"","suffix":""})
                .to_string(),
            ))
            .unwrap();
            let mut req = next(&server, "POST", "/api/local/uploads/test");
            assert_eq!(header(&req, "Zotero-API-Key"), None);
            assert_eq!(body(&mut req), PDF);
            req.respond(Response::empty(201)).unwrap();
            let mut req = next(&server, "POST", "/api/users/0/items/CHILD234/file");
            assert_eq!(header(&req, "If-None-Match"), Some("*"));
            assert_eq!(header(&req, "Zotero-API-Key"), Some("local-key"));
            assert_eq!(body(&mut req), b"upload=test");
            req.respond(Response::empty(if attempt == 0 { 500 } else { 204 }))
                .unwrap();
        }
    });

    let error = client
        .attach_pdf_from_url("PARENT23", &pdf_url)
        .unwrap_err();
    assert!(
        matches!(error, Error::Attachment { parent_key, attachment_key: Some(child), .. }
        if parent_key == "PARENT23" && child == "CHILD234")
    );
    let attachment = client
        .resume_pdf_from_url("PARENT23", "CHILD234", &pdf_url)
        .unwrap();
    assert_eq!(attachment.key, "CHILD234");
    worker.join().unwrap();
}

fn attach_server() -> (Server, String) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.server_addr());
    (server, base)
}

#[test]
fn rejects_non_pdf_download_before_creating_a_child() {
    let (server, base) = attach_server();
    let mut client = Client::new(&format!("{base}/api/"), Some("local-key".into())).unwrap();
    let worker = thread::spawn(move || {
        let req = next(&server, "GET", "/paper.pdf");
        req.respond(
            Response::from_string("<html>log in</html>")
                .with_header(Header::from_bytes("Content-Type", "text/html").unwrap()),
        )
        .unwrap();
        assert!(
            server
                .recv_timeout(Duration::from_millis(300))
                .unwrap()
                .is_none()
        );
    });
    let error = client
        .attach_pdf_from_url("PARENT23", &format!("{base}/paper.pdf"))
        .unwrap_err();
    assert!(error.attachment_key().is_none());
    assert!(matches!(&error, Error::Attachment { source, .. }
            if matches!(**source, Error::NotPdf { ref content_type, .. }
                if content_type.as_deref() == Some("text/html"))));
    worker.join().unwrap();
}

#[test]
fn refuses_upload_url_outside_the_local_server() {
    let (server, base) = attach_server();
    let mut client = Client::new(&format!("{base}/api/"), Some("local-key".into())).unwrap();
    let worker = thread::spawn(move || {
        let req = next(&server, "GET", "/paper.pdf");
        req.respond(Response::from_data(PDF)).unwrap();
        root(&server);
        let req = next(&server, "POST", "/api/users/0/items");
        req.respond(Response::from_string(CHILD)).unwrap();
        let req = next(&server, "POST", "/api/users/0/items/CHILD234/file");
        req.respond(Response::from_string(
            json!({"url":"http://other-host.invalid/upload","contentType":"application/pdf",
            "uploadKey":"test"})
            .to_string(),
        ))
        .unwrap();
        assert!(
            server
                .recv_timeout(Duration::from_millis(300))
                .unwrap()
                .is_none()
        );
    });
    let error = client
        .attach_pdf_from_url("PARENT23", &format!("{base}/paper.pdf"))
        .unwrap_err();
    assert_eq!(error.attachment_key(), Some("CHILD234"));
    assert!(error.to_string().contains("CHILD234"));
    worker.join().unwrap();
}

fn child_record(base: &str, parent: &str, md5: Option<String>) -> String {
    let mut data = json!({"itemType":"attachment","parentItem":parent,
        "linkMode":"imported_url","url":format!("{base}/paper.pdf")});
    if let Some(md5) = md5 {
        data["md5"] = json!(md5);
    }
    json!({"key":"CHILD234","version":2,"data":data}).to_string()
}

#[test]
fn resume_skips_upload_when_md5_already_matches() {
    let (server, base) = attach_server();
    let mut client = Client::new(&format!("{base}/api/"), Some("local-key".into())).unwrap();
    let record = child_record(&base, "PARENT23", Some(format!("{:x}", md5::compute(PDF))));
    let worker = thread::spawn(move || {
        let req = next(&server, "GET", "/api/users/0/items/CHILD234");
        req.respond(Response::from_string(record)).unwrap();
        let req = next(&server, "GET", "/paper.pdf");
        req.respond(Response::from_data(PDF)).unwrap();
        assert!(
            server
                .recv_timeout(Duration::from_millis(300))
                .unwrap()
                .is_none()
        );
    });
    let attachment = client
        .resume_pdf_from_url("PARENT23", "CHILD234", &format!("{base}/paper.pdf"))
        .unwrap();
    assert_eq!(attachment.key, "CHILD234");
    worker.join().unwrap();
}

#[test]
fn resume_names_the_mismatched_field_and_uploads_nothing() {
    let (server, base) = attach_server();
    let mut client = Client::new(&format!("{base}/api/"), Some("local-key".into())).unwrap();
    let record = child_record(&base, "OTHER234", None);
    let worker = thread::spawn(move || {
        let req = next(&server, "GET", "/api/users/0/items/CHILD234");
        req.respond(Response::from_string(record)).unwrap();
        assert!(
            server
                .recv_timeout(Duration::from_millis(300))
                .unwrap()
                .is_none()
        );
    });
    let error = client
        .resume_pdf_from_url("PARENT23", "CHILD234", &format!("{base}/paper.pdf"))
        .unwrap_err();
    assert!(error.to_string().contains("CHILD234"));
    assert!(matches!(&error, Error::Attachment { source, .. }
            if matches!(**source, Error::AttachmentMismatch { field: "parentItem", .. })));
    worker.join().unwrap();
}

#[test]
fn resume_replaces_a_changed_file_with_if_match() {
    let (server, base) = attach_server();
    let mut client = Client::new(&format!("{base}/api/"), Some("local-key".into())).unwrap();
    let record = child_record(&base, "PARENT23", Some("0".repeat(32)));
    let worker = thread::spawn(move || {
        let req = next(&server, "GET", "/api/users/0/items/CHILD234");
        req.respond(Response::from_string(record)).unwrap();
        let req = next(&server, "GET", "/paper.pdf");
        req.respond(Response::from_data(PDF)).unwrap();
        root(&server);
        let req = next(&server, "POST", "/api/users/0/items/CHILD234/file");
        assert_eq!(header(&req, "If-Match"), Some("0".repeat(32).as_str()));
        assert_eq!(header(&req, "If-None-Match"), None);
        req.respond(Response::from_string(r#"{"exists":1}"#))
            .unwrap();
    });
    client
        .resume_pdf_from_url("PARENT23", "CHILD234", &format!("{base}/paper.pdf"))
        .unwrap();
    worker.join().unwrap();
}

#[test]
fn unparsable_create_response_keeps_the_body() {
    let (server, base) = attach_server();
    let mut client = Client::new(&format!("{base}/api/"), Some("local-key".into())).unwrap();
    let draft: NewItem = serde_json::from_value(json!({"itemType":"book","title":"T"})).unwrap();
    let worker = thread::spawn(move || {
        root(&server);
        let req = next(&server, "POST", "/api/users/0/items");
        req.respond(Response::from_string("not json")).unwrap();
    });
    let error = client.create_item(&draft).unwrap_err();
    assert!(matches!(&error, Error::UnexpectedResponse { body, .. } if body == "not json"));
    worker.join().unwrap();
}

#[test]
fn rejects_reserved_fields_and_malformed_keys_without_a_request() {
    let mut client = Client::new("http://127.0.0.1:1/api/", None).unwrap();
    let draft: NewItem =
        serde_json::from_value(json!({"itemType":"book","title":"T","key":"ABCD2345"})).unwrap();
    assert!(matches!(
        client.create_item(&draft),
        Err(Error::Protocol(_))
    ));
    for key in ["../x", "abcd2345", "SHORT"] {
        assert!(
            matches!(client.get_item(key), Err(Error::Protocol(_))),
            "{key}"
        );
    }
}
