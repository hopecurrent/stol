//! **`STOL-ask-ends`.** `wait`, read from an answer's headers (plan item
//! 40.9; decision 0059, point 14).

use super::{MOST, http_date, wait};

/// RFC 9110's example date, `Sun, 06 Nov 1994 08:49:37 GMT`, in Unix
/// seconds.
const EXAMPLE: i64 = 784_111_777;

/// The time `seconds` before [`EXAMPLE`], in Unix milliseconds.
fn before(millis: u64) -> u64 {
    u64::try_from(EXAMPLE).unwrap_or_default() * 1000 - millis
}

fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
        .collect()
}

/// **`STOL-ask-ends`.** R2 reads `retry-after-ms` first, in milliseconds,
/// then `retry-after`: the first that reads decides, rounded up to a whole
/// second (decision 0059, point 14).
#[test]
fn stol_ask_ends_retry_after_ms_first_then_retry_after() {
    let both = headers(&[("retry-after-ms", "1500"), ("retry-after", "60")]);
    assert_eq!(wait(&both, 0), Some(2));
    assert_eq!(wait(&headers(&[("retry-after-ms", "999.5")]), 0), Some(1));
    assert_eq!(wait(&headers(&[("retry-after-ms", "3000")]), 0), Some(3));
    // One that does not read hands over to the next, as in R2.
    let unread = headers(&[("retry-after-ms", "soon"), ("retry-after", "20")]);
    assert_eq!(wait(&unread, 0), Some(20));
    // One that reads as zero or less decides, and gives none, as in R2.
    let zero = headers(&[("retry-after-ms", "0"), ("retry-after", "20")]);
    assert_eq!(wait(&zero, 0), None);
}

/// **`STOL-ask-ends`.** `Retry-After` as seconds, whole as RFC 9110 writes
/// it and decimal as R2 reads it, rounded up; its name in any case, white
/// space around it read past, and the first of two kept.
#[test]
fn stol_ask_ends_retry_after_as_seconds() {
    assert_eq!(wait(&headers(&[("retry-after", "20")]), 0), Some(20));
    assert_eq!(wait(&headers(&[("Retry-After", " 1.2 ")]), 0), Some(2));
    assert_eq!(wait(&headers(&[("RETRY-AFTER-MS", "10")]), 0), Some(1));
    let two = headers(&[("retry-after", "5"), ("retry-after", "50")]);
    assert_eq!(wait(&two, 0), Some(5));
    assert_eq!(wait(&headers(&[("x-retry-after", "5")]), 0), None);
    assert_eq!(wait(&[], 0), None);
}

/// **`STOL-ask-ends`.** `Retry-After` as an HTTP date, in each of RFC
/// 9110's three forms, measured from the time handed in and rounded up; a
/// date passed gives none.
#[test]
fn stol_ask_ends_retry_after_as_an_http_date() {
    for date in [
        "Sun, 06 Nov 1994 08:49:37 GMT",
        "Sunday, 06-Nov-94 08:49:37 GMT",
        "Sun Nov  6 08:49:37 1994",
    ] {
        let said = headers(&[("retry-after", date)]);
        assert_eq!(wait(&said, before(30_000)), Some(30), "{date}");
        assert_eq!(wait(&said, before(30_500)), Some(31), "{date}");
        assert_eq!(wait(&said, before(0)), None, "{date}");
        assert_eq!(wait(&said, before(0) + 5_000), None, "{date}");
    }
}

/// **`STOL-ask-ends`.** A hint of zero or less, or one that does not read,
/// gives no `wait`; infinity and NaN, which Python's `float` reads, are not
/// a wait.
#[test]
fn stol_ask_ends_no_wait_for_zero_less_or_unreadable() {
    for value in ["0", "-3", "0.0", "", "soon", "inf", "NaN", "1e999", "5 s"] {
        assert_eq!(
            wait(&headers(&[("retry-after", value)]), 0),
            None,
            "{value}"
        );
        assert_eq!(
            wait(&headers(&[("retry-after-ms", value)]), 0),
            None,
            "{value}"
        );
    }
}

/// **`STOL-ask-ends`.** A hint over one hour gives one hour (decision
/// 0059, point 14), in each form.
#[test]
fn stol_ask_ends_a_wait_is_one_hour_at_most() {
    assert_eq!(MOST, 3600);
    assert_eq!(wait(&headers(&[("retry-after", "86400")]), 0), Some(MOST));
    assert_eq!(wait(&headers(&[("retry-after", "3600")]), 0), Some(MOST));
    assert_eq!(wait(&headers(&[("retry-after", "3599.1")]), 0), Some(MOST));
    assert_eq!(
        wait(&headers(&[("retry-after-ms", "7200000")]), 0),
        Some(MOST)
    );
    let date = headers(&[("retry-after", "Sun, 06 Nov 1994 08:49:37 GMT")]);
    assert_eq!(wait(&date, 0), Some(MOST));
}

/// An HTTP date read loosely, as R2's `parsedate_tz` reads one: a numeric
/// zone or a named one, a two-digit year in 1969 to 2068, a leap day; and
/// not a date that is none.
#[test]
fn an_http_date_read_as_r2_reads_one() {
    for same in [
        "Sun, 06 Nov 1994 09:49:37 +0100",
        "Sun, 06 Nov 1994 03:49:37 -0500",
        "Sun, 06 Nov 1994 03:49:37 EST",
        "06 Nov 1994 08:49:37 UT",
        "Sun, 06 Nov 1994 08:49:37",
        "sun, 06 nov 1994 08:49:37 gmt",
    ] {
        assert_eq!(http_date(same), Some(EXAMPLE), "{same}");
    }
    assert_eq!(http_date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
    assert_eq!(http_date("Thu, 01-Jan-70 00:00:00 GMT"), Some(0));
    assert_eq!(
        http_date("Fri, 01-Jan-38 00:00:00 GMT"),
        http_date("Fri, 01 Jan 2038 00:00:00 GMT")
    );
    assert_eq!(
        http_date("Thu, 29 Feb 2024 00:00:00 GMT"),
        http_date("Fri, 01 Mar 2024 00:00:00 GMT").map(|next| next - 86_400)
    );
    for none in [
        "Sat, 29 Feb 2025 00:00:00 GMT",
        "Sun, 31 Apr 1994 08:49:37 GMT",
        "Sun, 06 Nov 1994",
        "Sun, 06 Nov 1994 24:00:00 GMT",
        "Sun, 06 Nov 1994 08:60:00 GMT",
        "Sun, 06 Nov 1994 08:49:37 PLANET",
        "Sun, 06 Nov 1994 08:49:37 +01",
        "Sun, 06 1994 08:49:37 GMT",
        "Sun, Nov 1994 08:49:37 GMT",
        "Sun, 00 Nov 1994 08:49:37 GMT",
        "1994-11-06T08:49:37Z",
        "",
    ] {
        assert_eq!(http_date(none), None, "{none}");
    }
}
