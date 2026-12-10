use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    thread,
};

use super::*;

fn loopback_fixture() -> (TcpListener, Service) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let service = Service {
        address: listener.local_addr().unwrap(),
        authorization: None,
    };
    (listener, service)
}

fn read_request(socket: &TcpStream) -> String {
    socket
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut reader = BufReader::new(socket);
    let mut request = String::new();
    reader.read_line(&mut request).unwrap();
    let mut length: usize = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
            break;
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
    }
    reader.read_exact(&mut vec![0; length]).unwrap();
    request
}

#[test]
fn registrations_are_dialed_only_on_http_loopback() {
    for (url, address) in [
        ("http://localhost:4132", "127.0.0.1:4132"),
        ("http://0.0.0.0:4132/", "127.0.0.1:4132"),
        ("http://127.0.0.2:4132", "127.0.0.2:4132"),
        ("http://[::]:4132", "[::1]:4132"),
        ("http://[::1]:4132", "[::1]:4132"),
    ] {
        assert_eq!(
            loopback_address(url),
            Some(address.parse().unwrap()),
            "{url}"
        );
    }
    for url in [
        "http://localhost.evil.invalid:4132",
        "http://192.168.1.1:4132",
        "http://127.0.0.1:0",
        "http://localhost",
        "https://localhost:4132",
        "http://user@localhost:4132",
        "http://localhost:4132/api",
        "http://localhost:4132/?query=1",
        "http://localhost:4132/#fragment",
    ] {
        assert_eq!(loopback_address(url), None, "{url}");
    }
}

#[test]
fn replacements_get_bounded_unicode_context_from_the_same_paragraph() {
    let text = "Private heading\nWe keep café notes. They’re useful.\nPrivate footnote";
    let at = text.find("café").unwrap();
    let range = at..at + "café".len();
    let request = Rewrite::from_draft(text, range.clone()).unwrap();
    let prompt = prompt(Scope::Word, &request);
    assert!(prompt.contains("We keep "));
    assert!(prompt.contains(" notes. They’re useful."));
    assert!(prompt.contains("café"));
    assert!(!prompt.contains("Private"));
    assert!(!request.matches(&text.replace("useful", "private"), range));

    let flank = "漢".repeat(CONTEXT_LIMIT);
    let text = format!("{flank}書{flank}");
    let request = Rewrite::from_draft(&text, flank.len()..flank.len() + "書".len()).unwrap();
    assert_eq!(request.passage, "書");
    assert_eq!(request.before.len(), CONTEXT_LIMIT - 1);
    assert_eq!(request.after.len(), CONTEXT_LIMIT - 1);
}

#[test]
fn generation_accepts_a_bounded_list_of_distinct_replacements() {
    let response = format!(
        "```json\n{}\n```",
        json!([
            "",
            "notes",
            " sketch ",
            "sketch",
            "new\nline",
            "a".repeat(3001),
            "plan",
            "map",
            "draft",
            "outline",
            "spare"
        ])
    );
    assert_eq!(
        decode_choices(Scope::Word, "notes", &response),
        Ok(["sketch", "plan", "map", "draft", "outline"]
            .map(String::from)
            .to_vec())
    );
    assert_eq!(
        decode_choices(Scope::Word, "notes", "plain text"),
        Err(SuggestError::InvalidResponse)
    );
    assert!(read_bounded(&b"abc"[..], 2).is_err());
}

#[test]
fn fallback_requires_a_missing_route_and_skips_tagged_provider_errors() {
    assert!(route_missing(StatusCode::NOT_FOUND, None));
    assert!(!route_missing(
        StatusCode::NOT_FOUND,
        generation_error(br#"{"_tag":"ProviderNotFound","message":"Provider not found"}"#).as_ref()
    ));
    assert!(!route_missing(StatusCode::UNAUTHORIZED, None));
}

#[test]
fn a_model_that_may_still_be_loading_is_starting() {
    let starting = |body: &[u8]| generation_error(body).unwrap().is_starting();
    assert!(starting(
        br#"{"_tag":"ServiceUnavailableError","message":"No model specified and no supported model is available"}"#
    ));
    assert!(starting(
        br#"{"_tag":"ModelNotFoundError","message":"Model not found: test/default"}"#
    ));
    assert!(starting(
        br#"{"message":"Model unavailable: test/default"}"#
    ));
    assert!(!starting(
        br#"{"_tag":"ProviderRequestError","message":"Forbidden","reason":"authentication","status":403}"#
    ));
}

/// Answers OpenCode 2.4.5's generate route gives, sorted by `_tag` and the provider's reason
/// rather than by their wording.
#[test]
fn each_kind_of_opencode_failure_has_its_own_message() {
    let cases: [(StatusCode, &[u8], SuggestError); 10] = [
        (
            StatusCode::NOT_FOUND,
            br#"{"_tag":"ModelNotFoundError","providerID":"nope","modelID":"nope","message":"Model not found: nope/nope"}"#,
            SuggestError::ModelUnavailable,
        ),
        (
            StatusCode::SERVICE_UNAVAILABLE,
            br#"{"_tag":"ServiceUnavailableError","message":"No model specified and no supported model is available"}"#,
            SuggestError::ModelUnavailable,
        ),
        (
            StatusCode::BAD_REQUEST,
            br#"{"_tag":"UnsupportedModelError","providerID":"p","modelID":"m","capability":"chat","message":"p/m is a image model, not a chat model"}"#,
            SuggestError::ModelUnavailable,
        ),
        (
            StatusCode::BAD_REQUEST,
            br#"{"_tag":"InvalidRequestError","message":"Missing key","kind":"Payload"}"#,
            SuggestError::RequestFailed,
        ),
        (
            StatusCode::BAD_GATEWAY,
            br#"{"_tag":"ProviderRequestError","providerID":"p","message":"Forbidden","reason":"authentication","status":403}"#,
            SuggestError::ProviderDenied,
        ),
        (
            StatusCode::BAD_GATEWAY,
            br#"{"_tag":"ProviderRequestError","providerID":"p","message":"Free usage limit reached","reason":"rate_limit","status":429}"#,
            SuggestError::RateLimited,
        ),
        (
            StatusCode::BAD_GATEWAY,
            br#"{"_tag":"ProviderRequestError","providerID":"p","message":"Overloaded","reason":"overloaded","status":529}"#,
            SuggestError::ProviderBusy,
        ),
        (
            StatusCode::BAD_GATEWAY,
            br#"{"_tag":"ProviderRequestError","providerID":"opencode-go","reason":"invalid_request","message":"This OpenCode Go model is hosted outside Europe and the United States.","status":400}"#,
            SuggestError::ProviderRejected,
        ),
        (
            StatusCode::BAD_GATEWAY,
            br#"{"_tag":"ProviderRequestError","providerID":"p","reason":"provider","message":"Internal error","status":500}"#,
            SuggestError::RequestFailed,
        ),
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            br#"{"message":"Model unavailable: p/m"}"#,
            SuggestError::ModelUnavailable,
        ),
    ];
    for (status, body, expected) in cases {
        assert_eq!(
            generated_text(status, body),
            Err(expected),
            "{}",
            String::from_utf8_lossy(body)
        );
    }
}

#[test]
fn only_answers_about_a_missing_or_loading_model_are_retried() {
    let starting = |body: &[u8]| generation_error(body).unwrap().is_starting();
    // Wording alone doesn't make a tagged failure a startup one.
    assert!(!starting(
        br#"{"_tag":"InvalidRequestError","message":"Model not found: in your prompt"}"#
    ));
    assert!(!starting(
        br#"{"_tag":"ProviderRequestError","reason":"provider","message":"Model unavailable: p/m"}"#
    ));
    assert!(!starting(br#"{"message":"No model specified"}"#));
}

#[test]
fn generation_sends_an_override_only_when_one_is_selected() {
    let payload = |model| {
        serde_json::from_slice::<serde_json::Value>(&generation_payload("a fixture", model))
            .unwrap()
    };
    let model = ModelRef {
        provider: "local".into(),
        id: "org/model".into(),
    };
    assert_eq!(payload(None), json!({"prompt": "a fixture"}));
    assert_eq!(
        payload(Some(&model)),
        json!({"prompt": "a fixture", "model": {"providerID": "local", "id": "org/model"}})
    );
}

#[test]
#[ignore = "requires permission to listen on loopback"]
fn cancellation_closes_the_socket_while_ureq_waits_for_a_reply() {
    let (listener, service) = loopback_fixture();
    let cancel = Cancellation::default();
    let (sent, waiting) = mpsc::channel();
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        assert_eq!(read_request(&socket), "GET /api/info HTTP/1.1\r\n");
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{")
            .unwrap();
        sent.send(()).unwrap();
        match socket.read(&mut [0]) {
            Ok(0) => {}
            Err(error) if error.kind() == io::ErrorKind::ConnectionReset => {}
            other => panic!("expected the client to disconnect, got {other:?}"),
        }
    });
    let request_cancel = cancel.clone();
    let (send_result, result) = mpsc::channel();
    let request = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        send_result
            .send(service.request("/api/info", None, RESPONSE_LIMIT, deadline, &request_cancel))
            .unwrap();
    });
    waiting.recv_timeout(Duration::from_secs(2)).unwrap();
    cancel.cancel();
    assert_eq!(
        result.recv_timeout(Duration::from_secs(1)).unwrap(),
        Err(SuggestError::Cancelled)
    );
    request.join().unwrap();
    server.join().unwrap();
}

#[test]
#[ignore = "requires permission to listen on loopback"]
fn generation_retries_the_same_route_once_when_the_model_is_starting() {
    for starting in [
        (
            "404 Not Found",
            r#"{"_tag":"ModelNotFoundError","message":"Model not found: test/default"}"#,
        ),
        // OpenCode's first answer after it boots a config location, before its models load.
        (
            "503 Service Unavailable",
            r#"{"_tag":"ServiceUnavailableError","message":"No model specified and no supported model is available"}"#,
        ),
    ] {
        retries_once(starting);
    }
}

fn retries_once(starting: (&'static str, &'static str)) {
    let (listener, service) = loopback_fixture();
    let server = thread::spawn(move || {
        for (status, body) in [starting, ("200 OK", r#"{"data":{"text":"[\"example\"]"}}"#)] {
            let (mut socket, _) = listener.accept().unwrap();
            assert_eq!(
                read_request(&socket),
                "POST /api/experimental/generate/text HTTP/1.1\r\n"
            );
            write!(
                socket,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    assert_eq!(
        service.generate("a fixture", None, deadline, &Cancellation::default()),
        Ok(r#"["example"]"#.into())
    );
    server.join().unwrap();
}

mod pbt;
