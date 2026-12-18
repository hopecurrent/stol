//! **`STOL-ask`.** The laptop sends the request an ask makes, and says what
//! came back (plan item 40.15; decision 0058, points 11, 12 and 22; decision
//! 0059, its table's rows for no answer and for an answer longer than
//! 1 MiB). The host made the request and reads the answer
//! ([`stol_host::host::Host::requests`], [`stol_host::host::Host::answered`]):
//! this only sends and reads, and decides nothing.
//!
//! - One `POST`, the request's headers and body, and nothing else: no
//!   redirect is followed (decision 0058, point 11), and no request is sent
//!   again (decision 0059, point 8: a weave's ways out are the one layer
//!   that retries; R3).
//! - No answer waited for past the request's limit, the body read
//!   included: past it, none came and the limit passed (the table's second
//!   row).
//! - The body read to [`BODY_MOST`] and one byte past it, so a longer body
//!   says the answer was longer (the table's fourth row), and no more is
//!   read.
//! - Neither the address nor a header's value is ever said: why none came
//!   is said without the address (decision 0031).
//!
//! The client is the one the laptop already posts events with, `reqwest`;
//! an ask runs no program, so it is sent from the laptop itself, with or
//! without an image.

use std::time::Duration;

use stol_host::ask::{Answer, BODY_MOST, Request};

/// The client every ask is sent with: one that follows no redirect
/// (decision 0058, point 11).
///
/// # Errors
///
/// Why no client could be built: only a system with no TLS roots to load.
pub fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| error.without_url().to_string())
}

/// **`STOL-ask`.** Send `request` with `client`, once, and say what came
/// back: the status, the headers and the body read to one byte past
/// [`BODY_MOST`]; or that none came, and whether the request's limit passed
/// first.
pub async fn send(client: &reqwest::Client, request: &Request) -> Answer {
    match tokio::time::timeout(request.limit, answer(client, request)).await {
        Ok(Ok(came)) => came,
        Ok(Err(error)) => none_came(error),
        Err(_) => Answer::NoneCame {
            why: format!("no answer within {:?}", request.limit),
            limit_passed: true,
        },
    }
}

/// The answer to `request`, read as [`send`] says, with no limit of its own
/// but the one `send` puts on it.
async fn answer(client: &reqwest::Client, request: &Request) -> Result<Answer, reqwest::Error> {
    let mut sent = client.post(&request.url).body(request.body.clone());
    for (name, value) in &request.headers {
        sent = sent.header(name.as_str(), value.as_str());
    }
    // A limit on the client's side too, so a stalled connection ends.
    let mut response = sent.timeout(limit_of(request.limit)).send().await?;
    let status = response.status().as_u16();
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.as_str().to_string(), value)
        })
        .collect();
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        body.extend_from_slice(&chunk);
        if body.len() > BODY_MOST {
            // One byte past the most says it was longer; the rest is not
            // read.
            body.truncate(BODY_MOST + 1);
            break;
        }
    }
    Ok(Answer::Came {
        status,
        headers,
        body,
    })
}

/// The limit put on the client's side of a request whose limit is `limit`:
/// a little past it, so the limit [`send`] keeps is the one that is met.
fn limit_of(limit: Duration) -> Duration {
    limit.saturating_add(Duration::from_secs(1))
}

/// No answer came, for `error`, said without the address (decision 0031).
fn none_came(error: reqwest::Error) -> Answer {
    Answer::NoneCame {
        limit_passed: error.is_timeout(),
        why: error.without_url().to_string(),
    }
}

#[cfg(test)]
mod tests;
