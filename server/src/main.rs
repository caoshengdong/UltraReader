use std::net::SocketAddr;
use std::path::PathBuf;

use ultra_reader_server::shelf::{Room, Shelf};
use ultra_reader_server::{Settings, router};

fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let settings = Settings {
        open: setting("ULTRA_OPEN").is_some_and(|value| value == "1"),
        admin: setting("ULTRA_ADMIN_TOKEN"),
        behind_proxy: setting("ULTRA_BEHIND_PROXY").is_some_and(|value| value == "1"),
        hourly: setting("ULTRA_HOURLY").and_then(|value| value.parse().ok()).unwrap_or(30),
    };
    if !settings.open && settings.admin.is_none() {
        eprintln!("ULTRA_ADMIN_TOKEN is not set: what is given stays unseen until someone can look at it");
    }
    let number = |name: &str| setting(name).and_then(|value| value.parse::<u64>().ok());
    let room = Room {
        bytes: number("ULTRA_ROOM_MB").map_or(Room::default().bytes, |megabytes| megabytes.saturating_mul(1024 * 1024)),
        pending: number("ULTRA_PENDING").map_or(Room::default().pending, |most| most as usize),
    };
    let folder = setting("ULTRA_DATA").map_or_else(|| PathBuf::from("contributions"), PathBuf::from);
    // Only this computer reaches it, unless it is told to listen elsewhere.
    let address = setting("ULTRA_LISTEN").unwrap_or_else(|| "127.0.0.1:8787".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("listening on {}", listener.local_addr()?);
    let app = router(Shelf::open(&folder, room)?, settings).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app).with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    }).await
}
