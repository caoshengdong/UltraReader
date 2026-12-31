use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::PathBuf;
use tower::ServiceExt;
use ultra_reader_server::shelf::{Room, Shelf};
use ultra_reader_server::{Settings, router};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("ultra-reader-server-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Self(folder)
    }

    fn server(&self, settings: Settings) -> Router {
        self.small_server(settings, Room::default())
    }

    fn small_server(&self, settings: Settings, room: Room) -> Router {
        router(Shelf::open(&self.0, room).unwrap(), settings)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn settings() -> Settings {
    Settings { open: false, admin: Some("an admin".into()), behind_proxy: false, hourly: 5 }
}

async fn ask(server: &Router, method: &str, path: &str, token: &str, body: Option<Value>) -> (StatusCode, Value) {
    ask_from(server, "10.0.0.1", method, path, token, body).await
}

async fn ask_from(server: &Router, from: &str, method: &str, path: &str, token: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(path).header("content-type", "application/json")
        .extension(ConnectInfo(SocketAddr::new(from.parse().unwrap(), 9)));
    if !token.is_empty() {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let request = request.body(body.map_or_else(Body::empty, |body| Body::from(body.to_string()))).unwrap();
    let answer = server.clone().oneshot(request).await.unwrap();
    let status = answer.status();
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn given(model: &str, file: &str) -> Value {
    json!({
        "format": 1, "licence": "CC0-1.0", "book": {"title": "史记（全本）", "author": "司马迁", "file": file}, "model": model, "read": [1, 2],
        "findings": {
            "claims": [
                {"kind": "person", "name": "项羽", "aliases": ["项王"], "about": "楚国将门之后。", "evidence": [{"part": 0, "spot": [0, 3], "from": 0, "to": 6}]},
                {"kind": "place", "name": "垓下"}],
            "links": [{"from": 0, "to": 1, "tie": "at", "label": "驻军"}]
        }
    })
}

#[tokio::test]
async fn something_is_given_looked_at_handed_out_and_taken_back() {
    let folder = Folder::new("whole");
    let server = folder.server(settings());
    let (status, answer) = ask(&server, "POST", "/v1/contributions", "", Some(given("a", "file-1"))).await;
    assert_eq!((status, &answer["state"]), (StatusCode::CREATED, &json!("pending")));
    let (id, secret) = (answer["id"].as_str().unwrap().to_owned(), answer["secret"].as_str().unwrap().to_owned());
    // The same again is known, and its secret is not told a second time.
    let (status, again) = ask(&server, "POST", "/v1/contributions", "", Some(given("a", "file-1"))).await;
    assert_eq!((status, &again["id"], again.get("secret")), (StatusCode::OK, &json!(id), None));

    // Nobody has it before it was looked at, and not everyone may look.
    assert_eq!(ask(&server, "GET", "/v1/books", "", None).await.1["books"], json!([]));
    assert_eq!(ask(&server, "GET", "/v1/contributions", "", None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(ask(&server, "POST", &format!("/v1/contributions/{id}/accept"), "a guess", None).await.0, StatusCode::UNAUTHORIZED);
    let (_, waiting) = ask(&server, "GET", "/v1/contributions", "an admin", None).await;
    assert_eq!((&waiting["contributions"][0]["id"], &waiting["contributions"][0]["entities"]), (&json!(id), &json!(2)));
    assert_eq!(ask(&server, "GET", &format!("/v1/contributions/{id}"), "an admin", None).await.1["model"], "a");
    assert_eq!(ask(&server, "POST", &format!("/v1/contributions/{id}/accept"), "an admin", None).await.0, StatusCode::OK);

    let (_, books) = ask(&server, "GET", "/v1/books?query=%E5%8F%B2%E8%AE%B0", "", None).await;
    let key = books["books"][0]["key"].as_str().unwrap().to_owned();
    assert_eq!(key, ultra_ontology::share::book_key("史记", "司马迁"));
    // The places are given for the very same file only.
    let (_, same) = ask(&server, "GET", &format!("/v1/books/{key}?file=file-1"), "", None).await;
    assert_eq!(same["findings"]["claims"][0]["evidence"][0]["spot"], json!([0, 3]));
    let (_, other) = ask(&server, "GET", &format!("/v1/books/{key}?file=file-2"), "", None).await;
    assert!(other["findings"]["claims"][0]["evidence"].as_array().is_none_or(Vec::is_empty));
    let (_, found) = ask(&server, "GET", "/v1/entities?query=%E9%A1%B9%E7%8E%8B", "", None).await;
    assert_eq!((&found["entities"][0]["name"], &found["entities"][0]["key"]), (&json!("项羽"), &json!(key)));

    // It is all there after a new start.
    let server = folder.server(settings());
    assert_eq!(ask(&server, "GET", "/v1/books", "", None).await.1["books"].as_array().unwrap().len(), 1);

    let path = format!("/v1/contributions/{id}/withdraw");
    assert_eq!(ask(&server, "POST", &path, "", Some(json!({"secret": "a guess"}))).await.0, StatusCode::NOT_FOUND);
    assert_eq!(ask(&server, "POST", &path, "", Some(json!({"secret": secret}))).await.0, StatusCode::OK);
    assert_eq!(ask(&server, "GET", &format!("/v1/books/{key}"), "", None).await.0, StatusCode::NOT_FOUND);
    // Nothing of what it said is left on the disk, nor the secret.
    let left: String = std::fs::read_dir(&folder.0).unwrap().map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap()).collect();
    assert!(!left.contains("项羽") && !left.contains(&secret));
}

#[tokio::test]
async fn what_should_not_come_in_is_refused() {
    let folder = Folder::new("refused");
    let server = folder.server(settings());
    let mut quoted = given("a", "f");
    quoted["findings"]["claims"][0]["evidence"][0]["quote"] = json!("项王军壁垓下");
    let (status, answer) = ask(&server, "POST", "/v1/contributions", "", Some(quoted)).await;
    assert_eq!((status, &answer["error"]), (StatusCode::UNPROCESSABLE_ENTITY, &json!("quotation")));
    assert_eq!(ask(&server, "POST", "/v1/contributions", "", Some(json!({"format": "x"}))).await.0, StatusCode::BAD_REQUEST);
    let large = json!({"format": 1, "licence": "x".repeat(13 * 1024 * 1024)});
    assert_eq!(ask(&server, "POST", "/v1/contributions", "", Some(large)).await.0, StatusCode::PAYLOAD_TOO_LARGE);
    // Tries count too.
    for _ in 0..2 {
        ask(&server, "POST", "/v1/contributions", "", Some(given("b", "f"))).await;
    }
    assert_eq!(ask(&server, "POST", "/v1/contributions", "", Some(given("c", "f"))).await.0, StatusCode::TOO_MANY_REQUESTS);
    // A name with a way out of the folder leads nowhere.
    assert_eq!(ask(&server, "POST", "/v1/contributions/..%2F..%2Fetc/withdraw", "", Some(json!({"secret": "x"}))).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn what_several_gave_is_handed_out_as_one() {
    let folder = Folder::new("several");
    let server = folder.server(Settings { open: true, admin: None, ..settings() });
    for (model, file) in [("a", "file-1"), ("b", "file-2"), ("c", "file-1")] {
        assert_eq!(ask(&server, "POST", "/v1/contributions", "", Some(given(model, file))).await.1["state"], "accepted");
    }
    let key = ultra_ontology::share::book_key("史记", "司马迁");
    let (_, whole) = ask(&server, "GET", &format!("/v1/books/{key}?file=file-1"), "", None).await;
    assert_eq!((whole["findings"]["claims"].as_array().unwrap().len(), &whole["model"]), (2, &json!("a, b, c")));
    // Without a token nobody is let in as one who looks.
    assert_eq!(ask(&server, "GET", "/v1/contributions", "", None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(ask(&server, "GET", "/v1/contributions", " ", None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn nobody_fills_the_server() {
    let folder = Folder::new("full");
    let server = folder.small_server(Settings { hourly: 2, ..settings() }, Room { bytes: 1024 * 1024, pending: 3 });
    // One with IPv6 is counted once, whatever address of theirs they come from.
    for (from, model, wanted) in [
        ("2001:db8::1", "a", StatusCode::CREATED), ("2001:db8::2", "b", StatusCode::CREATED), ("2001:db8::3", "c", StatusCode::TOO_MANY_REQUESTS),
        ("2001:db8:0:1::1", "c", StatusCode::CREATED), ("10.0.0.2", "d", StatusCode::INSUFFICIENT_STORAGE), ("::ffff:10.0.0.2", "a", StatusCode::OK), ("10.0.0.2", "e", StatusCode::TOO_MANY_REQUESTS),
    ] {
        assert_eq!(ask_from(&server, from, "POST", "/v1/contributions", "", Some(given(model, "f"))).await.0, wanted, "{from} {model}");
    }
    // One that is refused makes room again, and leaves nothing of what it said.
    let (_, waiting) = ask(&server, "GET", "/v1/contributions", "an admin", None).await;
    let id = waiting["contributions"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(ask(&server, "POST", &format!("/v1/contributions/{id}/reject"), "an admin", None).await.0, StatusCode::OK);
    assert!(!std::fs::read_to_string(folder.0.join(format!("{id}.json"))).unwrap().contains("项羽"));
    assert_eq!(ask(&server, "POST", &format!("/v1/contributions/{id}/accept"), "an admin", None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(ask_from(&server, "10.0.0.3", "POST", "/v1/contributions", "", Some(given("d", "f"))).await.0, StatusCode::CREATED);
    // The room is counted after a new start too.
    let server = folder.small_server(settings(), Room { bytes: 1024, pending: 9 });
    assert_eq!(ask_from(&server, "10.0.0.4", "POST", "/v1/contributions", "", Some(given("e", "f"))).await.0, StatusCode::INSUFFICIENT_STORAGE);
}

#[tokio::test]
async fn behind_a_proxy_everyone_is_counted() {
    let folder = Folder::new("proxy");
    let server = folder.server(Settings { behind_proxy: true, hourly: 1, ..settings() });
    // Without the header it is the connection that counts.
    assert_eq!(ask(&server, "POST", "/v1/contributions", "", Some(given("a", "f"))).await.0, StatusCode::CREATED);
    assert_eq!(ask(&server, "POST", "/v1/contributions", "", Some(given("b", "f"))).await.0, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_book_is_asked_for_by_many_at_once() {
    let folder = Folder::new("many");
    let server = folder.server(Settings { open: true, hourly: 50, ..settings() });
    for number in 0..6 {
        ask(&server, "POST", "/v1/contributions", "", Some(given(&format!("model {number}"), &format!("file-{number}")))).await;
    }
    let key = ultra_ontology::share::book_key("史记", "司马迁");
    let asked: Vec<_> = (0..40).map(|number| {
        let (server, path) = (server.clone(), format!("/v1/books/{key}?file=file-{}", number % 8));
        tokio::spawn(async move { ask(&server, "GET", &path, "", None).await })
    }).collect();
    for (number, asked) in asked.into_iter().enumerate() {
        let (status, book) = asked.await.unwrap();
        assert_eq!(status, StatusCode::OK);
        // Files 6 and 7 are nobody's: there are no places for them.
        let places = book["findings"]["claims"].as_array().unwrap().iter().any(|claim| claim["evidence"].as_array().is_some_and(|places| !places.is_empty()));
        assert_eq!(places, number % 8 < 6);
    }
    // What is given afterwards is there at once.
    let mut more = given("later", "file-0");
    more["findings"]["claims"][1]["name"] = json!("鸿门");
    ask(&server, "POST", "/v1/contributions", "", Some(more)).await;
    let (_, book) = ask(&server, "GET", &format!("/v1/books/{key}?file=file-0"), "", None).await;
    assert!(book["findings"]["claims"].as_array().unwrap().iter().any(|claim| claim["name"] == "鸿门"));
}
