//! The server readers give their findings to. It has no accounts: whoever gives something gets a
//! secret to take it back with. Nothing is handed out before someone looked at it, unless the
//! server is told otherwise. Addresses are held in memory for an hour, to count. What stands for one
//! after that is a number that means nothing without this run of the program. Neither is written anywhere.

pub mod shelf;

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequest, Path, Query, Request, State as Shared};
use axum::http::{Extensions, HeaderMap, StatusCode, header};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shelf::{Book, Given, Giver, Shelf, State};
use tokio::sync::Semaphore;
use ultra_ontology::share::Contribution;

/// The largest book of findings that is taken, in bytes.
const LARGEST: usize = 12 * 1024 * 1024;
const HOUR: Duration = Duration::from_secs(3600);
/// Whoever sends or takes longer than this is let go.
const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default)]
pub struct Settings {
    /// Hands out what comes in without anyone looking at it.
    pub open: bool,
    /// For those who look at what was given. Without one nobody can.
    pub admin: Option<String>,
    /// Takes the address from `X-Forwarded-For`: only behind a proxy that writes it.
    pub behind_proxy: bool,
    /// How many contributions one address may give in an hour.
    pub hourly: usize,
}

struct App {
    shelf: Mutex<Shelf>,
    settings: Settings,
    seen: Mutex<HashMap<IpAddr, Vec<Instant>>>,
    /// Makes numbers of addresses, others with every start.
    numbers: RandomState,
    /// Few are taken in at a time, for each may be large, and few are joined or searched.
    /// Whoever computes something holds its place until that is done, also when nobody waits for it any more.
    coming: Arc<Semaphore>,
    working: Arc<Semaphore>,
}

/// What one sender is counted by. A home with IPv6 has more addresses than could be counted, mostly those of a /56.
fn sender(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => IpAddr::V6(Ipv6Addr::from_bits(address.to_bits() & !(u128::MAX >> 56))),
        address => address,
    }
}

impl App {
    /// Does something with the shelf where waiting for it, or for the disk, holds up nobody else.
    async fn shelf<T: Send + 'static>(self: &Arc<Self>, act: impl FnOnce(&mut Shelf) -> T + Send + 'static) -> std::io::Result<T> {
        let app = self.clone();
        tokio::task::spawn_blocking(move || act(&mut app.shelf.lock().unwrap_or_else(|broken| broken.into_inner()))).await.map_err(std::io::Error::other)
    }

    fn may_give(&self, from: Option<IpAddr>) -> bool {
        let Some(from) = from else { return true };
        let now = Instant::now();
        let mut seen = self.seen.lock().unwrap_or_else(|broken| broken.into_inner());
        seen.retain(|_, times| {
            times.retain(|time| now.duration_since(*time) < HOUR);
            !times.is_empty()
        });
        let times = seen.entry(sender(from)).or_default();
        if times.len() >= self.settings.hourly {
            return false;
        }
        times.push(now);
        true
    }

    fn is_admin(&self, headers: &HeaderMap) -> bool {
        let given = headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok()).and_then(|value| value.strip_prefix("Bearer "));
        // Compared by what they hash to, so that the time it takes tells nothing.
        matches!((given, &self.settings.admin), (Some(given), Some(admin)) if !admin.is_empty() && Sha256::digest(given) == Sha256::digest(admin))
    }
}

fn no(status: StatusCode, error: &str) -> Response {
    (status, Json(json!({"error": error}))).into_response()
}

fn failed(error: std::io::Error) -> Response {
    eprintln!("could not keep it: {error}");
    no(StatusCode::INTERNAL_SERVER_ERROR, "failed")
}

fn address(app: &App, extensions: &Extensions, headers: &HeaderMap) -> Option<IpAddr> {
    // The last one is what the proxy itself saw; those before it can be made up.
    let told = || headers.get_all("x-forwarded-for").iter().next_back()?.to_str().ok()?.rsplit(',').next()?.trim().parse().ok();
    let connected = || extensions.get::<ConnectInfo<SocketAddr>>().map(|ConnectInfo(address)| address.ip());
    if app.settings.behind_proxy { told().or_else(connected) } else { connected() }
}

async fn in_time(request: Request, next: Next) -> Response {
    tokio::time::timeout(PATIENCE, next.run(request)).await.unwrap_or_else(|_| no(StatusCode::REQUEST_TIMEOUT, "failed"))
}

async fn health() -> Json<Value> {
    Json(json!({"name": "ultra-reader-server", "format": ultra_ontology::share::FORMAT, "licence": ultra_ontology::share::LICENCE}))
}

async fn give(Shared(app): Shared<Arc<App>>, request: Request) -> Response {
    // Asked before anything of it is read.
    if !app.may_give(address(&app, request.extensions(), request.headers())) {
        return no(StatusCode::TOO_MANY_REQUESTS, "too_often");
    }
    let hash = request.headers().get("x-secret-sha256").and_then(|value| value.to_str().ok()).map(str::to_owned);
    if hash.as_ref().is_some_and(|hash| hash.len() != 64 || !hash.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))) {
        return no(StatusCode::BAD_REQUEST, "format");
    }
    let from = address(&app, request.extensions(), request.headers()).map(|from| app.numbers.hash_one(sender(from)));
    let Ok(turn) = app.coming.clone().acquire_owned().await else { return no(StatusCode::SERVICE_UNAVAILABLE, "failed") };
    let given: Contribution = match Json::from_request(request, &()).await {
        Ok(Json(given)) => given,
        Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => return no(StatusCode::PAYLOAD_TOO_LARGE, "too_much"),
        Err(_) => return no(StatusCode::BAD_REQUEST, "format"),
    };
    let open = app.settings.open;
    let checked = tokio::task::spawn_blocking(move || {
        let _turn = turn;
        given.check().map(|()| given)
    }).await;
    let given = match checked {
        Ok(Ok(given)) => given,
        Ok(Err(refused)) => return no(StatusCode::UNPROCESSABLE_ENTITY, refused.name()),
        Err(error) => return failed(std::io::Error::other(error)),
    };
    match app.shelf(move |shelf| shelf.take(given, open, Giver { from, hash })).await.flatten() {
        Ok(Given::New { id, secret, state }) => (StatusCode::CREATED, Json(json!({"id": id, "secret": secret, "state": state}))).into_response(),
        Ok(Given::Known { id, state, yours }) => Json(json!({"id": id, "state": state, "yours": yours})).into_response(),
        Ok(Given::Full) => no(StatusCode::INSUFFICIENT_STORAGE, "full"),
        Ok(Given::Enough) => no(StatusCode::TOO_MANY_REQUESTS, "enough"),
        Err(error) => failed(error),
    }
}

#[derive(Deserialize)]
struct Secret {
    secret: String,
}

async fn withdraw(Shared(app): Shared<Arc<App>>, Path(id): Path<String>, Json(Secret { secret }): Json<Secret>) -> Response {
    match app.shelf(move |shelf| shelf.withdraw(&id, &secret)).await.flatten() {
        Ok(true) => Json(json!({"state": State::Withdrawn})).into_response(),
        Ok(false) => no(StatusCode::NOT_FOUND, "unknown"),
        Err(error) => failed(error),
    }
}

#[derive(Deserialize)]
struct Those {
    #[serde(default = "waiting")]
    state: State,
}

const fn waiting() -> State {
    State::Pending
}

async fn those(Shared(app): Shared<Arc<App>>, headers: HeaderMap, Query(Those { state }): Query<Those>) -> Response {
    if !app.is_admin(&headers) {
        return no(StatusCode::UNAUTHORIZED, "not_allowed");
    }
    match app.shelf(move |shelf| shelf.those(state)).await {
        Ok(those) => Json(json!({"contributions": those})).into_response(),
        Err(error) => failed(error),
    }
}

async fn look(Shared(app): Shared<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    if !app.is_admin(&headers) {
        return no(StatusCode::UNAUTHORIZED, "not_allowed");
    }
    match app.shelf(move |shelf| shelf.one(&id)).await.flatten() {
        Ok(Some(one)) => Json(one).into_response(),
        Ok(None) => no(StatusCode::NOT_FOUND, "unknown"),
        Err(error) => failed(error),
    }
}

async fn judge(app: Arc<App>, headers: HeaderMap, id: String, state: State) -> Response {
    if !app.is_admin(&headers) {
        return no(StatusCode::UNAUTHORIZED, "not_allowed");
    }
    let of = id.clone();
    match app.shelf(move |shelf| shelf.judge(&of, state)).await.flatten() {
        Ok(true) => Json(json!({"id": id, "state": state})).into_response(),
        Ok(false) => no(StatusCode::NOT_FOUND, "unknown"),
        Err(error) => failed(error),
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Wanted {
    query: String,
    file: String,
}

async fn books(Shared(app): Shared<Arc<App>>, Query(wanted): Query<Wanted>) -> Response {
    match app.shelf(move |shelf| shelf.books(&wanted.query, 100)).await {
        Ok(books) => Json(json!({"books": books})).into_response(),
        Err(error) => failed(error),
    }
}

async fn book(Shared(app): Shared<Arc<App>>, Path(key): Path<String>, Query(wanted): Query<Wanted>) -> Response {
    let look = async || {
        let (key, file) = (key.clone(), wanted.file.clone());
        app.shelf(move |shelf| shelf.book(&key, &file)).await
    };
    let mut found = look().await;
    if matches!(found, Ok(Some(Book::Join(_)))) {
        let Ok(turn) = app.working.clone().acquire_owned().await else { return no(StatusCode::SERVICE_UNAVAILABLE, "failed") };
        // Another one may have asked for the same while this one waited.
        found = look().await;
        if let Ok(Some(Book::Join(joining))) = found {
            // It is held ready even when whoever asked has gone: the next one need not wait for it.
            let joined = tokio::task::spawn_blocking(move || {
                let _turn = turn;
                let book = joining.join()?;
                app.shelf.lock().unwrap_or_else(|broken| broken.into_inner()).joined(joining, &book);
                Some(book)
            }).await;
            return match joined {
                Ok(Some(book)) => Json(&*book).into_response(),
                _ => no(StatusCode::INTERNAL_SERVER_ERROR, "failed"),
            };
        }
    }
    match found {
        Ok(Some(Book::Ready(book))) => Json(&*book).into_response(),
        Ok(_) => no(StatusCode::NOT_FOUND, "unknown"),
        Err(error) => failed(error),
    }
}

async fn entities(Shared(app): Shared<Arc<App>>, Query(wanted): Query<Wanted>) -> Response {
    let Ok(turn) = app.working.clone().acquire_owned().await else { return no(StatusCode::SERVICE_UNAVAILABLE, "failed") };
    let all = match app.shelf(|shelf| shelf.all()).await {
        Ok(all) => all,
        Err(error) => return failed(error),
    };
    match tokio::task::spawn_blocking(move || {
        let _turn = turn;
        shelf::entities(&all, &wanted.query, 100)
    }).await {
        Ok(found) => Json(json!({"entities": found})).into_response(),
        Err(error) => failed(std::io::Error::other(error)),
    }
}

/// A file of the page for looking at what was given. It shows what strangers wrote, so it may run
/// and load nothing but its own files, wherever that text would lead.
fn page(kind: &'static str, content: &'static str) -> axum::routing::MethodRouter<Arc<App>> {
    get(move || async move {
        ([
            (header::CONTENT_TYPE, kind), (header::X_CONTENT_TYPE_OPTIONS, "nosniff"), (header::REFERRER_POLICY, "no-referrer"), (header::CACHE_CONTROL, "no-cache"),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"),
        ], content)
    })
}

pub fn router(shelf: Shelf, settings: Settings) -> Router {
    let app = Arc::new(App { shelf: Mutex::new(shelf), settings, seen: Mutex::default(), numbers: RandomState::new(),
        coming: Arc::new(Semaphore::new(16)), working: Arc::new(Semaphore::new(2)) });
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/contributions", post(give).get(those))
        .route("/v1/contributions/{id}", get(look))
        .route("/v1/contributions/{id}/withdraw", post(withdraw).layer(DefaultBodyLimit::max(1024)))
        .route("/v1/contributions/{id}/accept", post(|Shared(app): Shared<Arc<App>>, headers: HeaderMap, Path(id): Path<String>| judge(app, headers, id, State::Accepted)))
        .route("/v1/contributions/{id}/reject", post(|Shared(app): Shared<Arc<App>>, headers: HeaderMap, Path(id): Path<String>| judge(app, headers, id, State::Rejected)))
        .route("/v1/books", get(books))
        .route("/v1/books/{key}", get(book))
        .route("/v1/entities", get(entities))
        .route("/review", page("text/html; charset=utf-8", include_str!("review/review.html")))
        .route("/review.css", page("text/css; charset=utf-8", include_str!("review/review.css")))
        .route("/review.js", page("text/javascript; charset=utf-8", include_str!("review/review.js")))
        .layer(DefaultBodyLimit::max(LARGEST))
        .layer(from_fn(in_time))
        .with_state(app)
}
