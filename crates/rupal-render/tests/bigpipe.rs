//! Spike S5: stream a page with 2 lazy placeholders.

use axum::Router;
use axum::routing::get;
use http_body_util::BodyExt;
use rupal_render::bigpipe::{self, Placeholder, START_SIGNAL, STOP_SIGNAL};
use std::time::{Duration, Instant};
use tower::ServiceExt;

fn page() -> axum::body::Body {
    let fast = Placeholder::new("callback=fast&token=a", async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        "<p>fast block</p>".to_string()
    });
    let slow = Placeholder::new("callback=slow&token=b", async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        "<p>slow block</p>".to_string()
    });
    let pre = format!(
        "<!DOCTYPE html><html><body><main>{}{}</main>",
        slow.skeleton_markup(),
        fast.skeleton_markup()
    );
    bigpipe::body(pre, vec![slow, fast], "</body></html>".to_string())
}

#[tokio::test]
async fn skeleton_first_then_replacements_then_stop() {
    let app = Router::new().route("/", get(|| async { page() }));
    let start = Instant::now();
    let response = app
        .oneshot(
            axum::http::Request::get("/")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let mut body = response.into_body();
    let mut chunks: Vec<(Duration, String)> = Vec::new();
    while let Some(frame) = body.frame().await {
        if let Ok(data) = frame.unwrap().into_data() {
            chunks.push((start.elapsed(), String::from_utf8(data.to_vec()).unwrap()));
        }
    }
    let texts: Vec<&str> = chunks.iter().map(|(_, s)| s.as_str()).collect();

    // 1. The skeleton comes first and before any builder is done.
    assert!(texts[0].contains(r#"data-big-pipe-placeholder-id="callback=slow&amp;token=b""#));
    assert!(
        chunks[0].0 < Duration::from_millis(80),
        "skeleton at {:?}",
        chunks[0].0
    );
    assert!(texts[1].contains(START_SIGNAL));
    // 2. The fast replacement comes before the slow one (completion order).
    assert!(texts[2].contains("fast block"));
    assert!(texts[3].contains("slow block"));
    assert!(texts[3].contains(
        r#"data-big-pipe-replacement-for-placeholder-with-id="callback=slow&amp;token=b""#
    ));
    assert!(texts[3].contains(r#""command":"insert","method":"replaceWith""#));
    assert!(
        texts[3]
            .contains(r#""selector":"[data-big-pipe-placeholder-id=\"callback=slow&token=b\"]""#)
    );
    // 3. Builders run at the same time: total time is near the slowest, not the sum.
    let total = chunks.last().unwrap().0;
    assert!(total < Duration::from_millis(380), "total {total:?}");
    assert!(texts[4].contains(STOP_SIGNAL));
    assert_eq!(texts[5], "</body></html>");
}

#[test]
fn replacement_escapes_script_end_tag() {
    let chunk = bigpipe::replacement_chunk("x", "<script>a()</script>");
    assert_eq!(chunk.matches("</script>").count(), 1);
}
