//! **`STOL-ask`.** The laptop sends an ask's request to an address each
//! test serves on its own machine, and says what came back. Nothing reaches
//! the network.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::post;
use stol_host::ask::{Answer, BODY_MOST, Request};

use super::{client, send};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Serve `app` on a free port of this machine; its address.
async fn serve(app: Router) -> std::io::Result<String> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    tokio::spawn(async move { axum::serve(listener, app).await });
    Ok(format!("http://{address}"))
}

/// The request of ask 7 to `url`, with a key and a body, waited for
/// `limit`.
fn request(url: &str, limit: Duration) -> Request {
    Request {
        number: 7,
        url: url.to_string(),
        headers: vec![
            ("Content-Type".to_string(), "application/json".to_string()),
            ("Authorization".to_string(), "Bearer k".to_string()),
        ],
        body: br#"{"model":"m"}"#.to_vec(),
        limit,
    }
}

/// **`STOL-ask`.** One `POST`, with the request's headers and body, and
/// what came back said whole: the status, the headers and the body.
#[tokio::test]
async fn stol_ask_one_post_and_the_answer_said_whole() -> TestResult {
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let app = Router::new().route(
        "/v1/chat/completions",
        post(move |headers: HeaderMap, body: Bytes| {
            let counted = Arc::clone(&counted);
            async move {
                counted.fetch_add(1, Ordering::SeqCst);
                let said = format!(
                    "{} {} {}",
                    headers[header::CONTENT_TYPE].to_str().unwrap_or_default(),
                    headers[header::AUTHORIZATION].to_str().unwrap_or_default(),
                    String::from_utf8_lossy(&body)
                );
                (StatusCode::CREATED, [("x-request-id", "req-1")], said)
            }
        }),
    );
    let url = format!("{}/v1/chat/completions", serve(app).await?);
    let answer = send(&client()?, &request(&url, Duration::from_secs(10))).await;
    let Answer::Came {
        status,
        headers,
        body,
    } = answer
    else {
        return Err(format!("{answer:?}").into());
    };
    assert_eq!(status, 201);
    assert!(headers.contains(&("x-request-id".to_string(), "req-1".to_string())));
    assert_eq!(body, br#"application/json Bearer k {"model":"m"}"#);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    Ok(())
}

/// **`STOL-ask-ends`.** A redirect is not followed: it is the answer.
#[tokio::test]
async fn stol_ask_ends_a_redirect_is_not_followed() -> TestResult {
    let followed = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&followed);
    let app = Router::new()
        .route(
            "/v1/chat/completions",
            post(|| async {
                (
                    StatusCode::TEMPORARY_REDIRECT,
                    [(header::LOCATION, "/elsewhere")],
                )
            }),
        )
        .route(
            "/elsewhere",
            post(move || {
                counted.fetch_add(1, Ordering::SeqCst);
                async { "followed" }
            }),
        );
    let url = format!("{}/v1/chat/completions", serve(app).await?);
    let answer = send(&client()?, &request(&url, Duration::from_secs(10))).await;
    assert!(
        matches!(answer, Answer::Came { status: 307, .. }),
        "{answer:?}"
    );
    assert_eq!(followed.load(Ordering::SeqCst), 0);
    Ok(())
}

/// **`STOL-ask-ends`.** A body longer than 1 MiB is read to one byte past
/// it, and no further.
#[tokio::test]
async fn stol_ask_ends_a_body_is_read_to_one_byte_past_a_mebibyte() -> TestResult {
    let app = Router::new().route(
        "/v1/chat/completions",
        post(|| async { vec![b'x'; BODY_MOST * 2].into_response() }),
    );
    let url = format!("{}/v1/chat/completions", serve(app).await?);
    let answer = send(&client()?, &request(&url, Duration::from_secs(30))).await;
    let Answer::Came { body, .. } = answer else {
        return Err(format!("{answer:?}").into());
    };
    assert_eq!(body.len(), BODY_MOST + 1);
    Ok(())
}

/// **`STOL-ask-ends`.** No answer within the request's limit: none came,
/// and the limit passed.
#[tokio::test]
async fn stol_ask_ends_no_answer_within_the_limit() -> TestResult {
    let app = Router::new().route(
        "/v1/chat/completions",
        post(|| async {
            tokio::time::sleep(Duration::from_secs(10)).await;
            "late"
        }),
    );
    let url = format!("{}/v1/chat/completions", serve(app).await?);
    let answer = send(&client()?, &request(&url, Duration::from_millis(200))).await;
    assert!(
        matches!(
            answer,
            Answer::NoneCame {
                limit_passed: true,
                ..
            }
        ),
        "{answer:?}"
    );
    Ok(())
}

/// **`STOL-ask-ends`** / decision 0031. No connection: none came, the limit
/// did not pass, and why is said without the address.
#[tokio::test]
async fn stol_ask_ends_no_connection_is_said_without_the_address() -> TestResult {
    // A port bound and let go: nothing listens there.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    drop(listener);
    let url = format!("http://{address}/v1/chat/completions");
    let answer = send(&client()?, &request(&url, Duration::from_secs(10))).await;
    let Answer::NoneCame { why, limit_passed } = answer else {
        return Err(format!("{answer:?}").into());
    };
    assert!(!limit_passed);
    assert!(!why.contains(&address.port().to_string()), "{why}");
    assert!(!why.contains("127.0.0.1"), "{why}");
    Ok(())
}
