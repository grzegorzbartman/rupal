//! The client against a local HTTP server (no network): user agent,
//! timeout, proxy and `proxy.no`, settings merge, the services.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_http_client::{
    ClientFactory, HttpClientFactoryService, HttpClientService, default_user_agent,
};
use rupal_kernel::{CoreExtension, HttpClientConfig, HttpProxyConfig, Kernel, Settings};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

/// A server that answers each request with `ok` (or never, with `hang`)
/// and sends the request head to the channel.
async fn server(hang: bool) -> (String, mpsc::UnboundedReceiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            let tx = tx.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match sock.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let _ = tx.send(String::from_utf8_lossy(&buf).into_owned());
                if hang {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    return;
                }
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    )
                    .await;
            });
        }
    });
    (format!("127.0.0.1:{}", addr.port()), rx)
}

/// Settings that never use the system proxy for the local server.
fn direct() -> HttpClientConfig {
    HttpClientConfig {
        proxy: HttpProxyConfig {
            http: Some("http://127.0.0.1:9".into()),
            https: None,
            no: vec!["127.0.0.1".into()],
        },
        ..HttpClientConfig::default()
    }
}

#[tokio::test]
async fn sends_the_rupal_user_agent() {
    let (addr, mut rx) = server(false).await;
    let client = ClientFactory::new(direct())
        .from_options(&HttpClientConfig::default())
        .unwrap();
    let body = client
        .get(format!("http://{addr}/x"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(body, "ok");
    let head = rx.recv().await.unwrap();
    assert!(head.starts_with("GET /x HTTP/1.1\r\n"), "{head}");
    let ua = default_user_agent();
    // The Rupal part is the workspace version: a
    // literal here failed the release dry run after the version bump.
    assert_eq!(
        ua,
        format!(
            "Drupal/12.0.0-rc1 (+https://www.drupal.org/) Rupal/{}",
            env!("CARGO_PKG_VERSION")
        )
    );
    assert!(
        head.to_ascii_lowercase()
            .contains(&format!("user-agent: {}", ua.to_ascii_lowercase())),
        "{head}"
    );
}

#[tokio::test]
async fn options_override_settings() {
    let (addr, mut rx) = server(false).await;
    let factory = ClientFactory::new(HttpClientConfig {
        user_agent: Some("Site/1".into()),
        ..direct()
    });
    let options = HttpClientConfig {
        user_agent: Some("Caller/2".into()),
        ..HttpClientConfig::default()
    };
    assert_eq!(factory.config(&options).timeout, Some(30.0));
    let client = factory.from_options(&options).unwrap();
    client.get(format!("http://{addr}/")).send().await.unwrap();
    let head = rx.recv().await.unwrap().to_ascii_lowercase();
    assert!(head.contains("user-agent: caller/2"), "{head}");
}

#[tokio::test]
async fn times_out() {
    let (addr, _rx) = server(true).await;
    let client = ClientFactory::new(HttpClientConfig {
        timeout: Some(0.3),
        ..direct()
    })
    .from_options(&HttpClientConfig::default())
    .unwrap();
    let started = std::time::Instant::now();
    let err = client
        .get(format!("http://{addr}/slow"))
        .send()
        .await
        .unwrap_err();
    assert!(err.is_timeout(), "{err}");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn uses_the_proxy_of_the_settings() {
    // The local server plays the proxy: it gets the absolute URL.
    let (proxy, mut rx) = server(false).await;
    let client = ClientFactory::new(HttpClientConfig {
        proxy: HttpProxyConfig {
            http: Some(format!("http://{proxy}")),
            https: None,
            no: vec!["localhost".into()],
        },
        ..HttpClientConfig::default()
    })
    .from_options(&HttpClientConfig::default())
    .unwrap();
    let body = client
        .get("http://updates.example.invalid/release-history")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(body, "ok");
    let head = rx.recv().await.unwrap();
    assert!(
        head.starts_with("GET http://updates.example.invalid/release-history HTTP/1.1\r\n"),
        "{head}"
    );
}

#[tokio::test]
async fn settings_build_the_services() {
    let (addr, mut rx) = server(false).await;
    let settings = Settings {
        http_client_config: HttpClientConfig {
            user_agent: Some("FromSettings/1".into()),
            ..direct()
        },
        ..Settings::default()
    };
    let kernel = Kernel::boot_with_settings(CoreExtension::default(), Arc::new(settings)).unwrap();
    let snapshot = kernel.snapshot();
    let services = snapshot.services();
    let factory = services.get::<HttpClientFactoryService>().unwrap();
    assert_eq!(
        factory.config(&HttpClientConfig::default()).proxy.no,
        ["127.0.0.1"]
    );
    let client = services.get::<HttpClientService>().unwrap();
    client.get(format!("http://{addr}/")).send().await.unwrap();
    let head = rx.recv().await.unwrap().to_ascii_lowercase();
    assert!(head.contains("user-agent: fromsettings/1"), "{head}");
}

#[test]
fn bad_proxy_url_is_an_error() {
    let err = ClientFactory::new(HttpClientConfig {
        proxy: HttpProxyConfig {
            http: Some("::not a url".into()),
            ..HttpProxyConfig::default()
        },
        ..HttpClientConfig::default()
    })
    .from_options(&HttpClientConfig::default())
    .unwrap_err();
    assert!(err.to_string().contains("invalid proxy URL"), "{err}");
}
