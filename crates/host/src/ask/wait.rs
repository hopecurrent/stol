//! **`STOL-ask-ends`.** How long the service said to wait, read from an
//! answer's headers (plan item 40.9; decision 0059, point 14). Each rule
//! names where it comes from: R2 is openai-python at `f907aad`, its
//! `_parse_retry_after_header` in `src/openai/_base_client.py`; R3 is
//! OpenAI's guide to rate limits (`design/what-ask-follows.md`).

/// The longest `wait`, in seconds: one hour (decision 0059, point 14).
pub(crate) const MOST: u64 = 60 * 60;

/// **`STOL-ask-ends`.** The `wait` an answer's `headers` say, in whole
/// seconds, measured from `now`, the time the host got the answer with, in
/// Unix milliseconds:
///
/// 1. `retry-after-ms`, in milliseconds, whole or decimal (R2);
/// 2. else `retry-after` as seconds, whole or decimal (R2; R3, "honor
///    `Retry-After`");
/// 3. else `retry-after` as an HTTP date, less `now` (R2; RFC 9110, section
///    10.2.3).
///
/// The first header that reads decides, as in R2: one that reads as zero
/// or less gives none, and does not hand over to the next. A header that
/// does not read hands over to the next. The hint is rounded up to a whole
/// second, and one over [`MOST`] gives [`MOST`] (decision 0059, point 14).
/// A header's name is read in any case (RFC 9110, section 5.1); of two
/// with one name, the first.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "plan item 40.10 reads the wait of an answer")
)]
pub(crate) fn wait(headers: &[(String, String)], now: u64) -> Option<u64> {
    let header = |name: &str| {
        headers
            .iter()
            .find(|(written, _)| written.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim())
    };
    let millis = header("retry-after-ms").and_then(number);
    let seconds = || {
        let after = header("retry-after")?;
        number(after)
            .map(|seconds| seconds * 1000.0)
            // Millisecond counts of real dates are far below 2^53: exact.
            .or_else(|| http_date(after).map(|date| date as f64 * 1000.0 - now as f64))
    };
    let hint = millis.or_else(seconds)?;
    if hint <= 0.0 {
        return None;
    }
    // Positive, and no larger than one hour once capped: the cast is exact.
    Some((hint / 1000.0).ceil().min(MOST as f64) as u64)
}

/// A number written in decimal, as R2 reads one with Python's `float`:
/// digits with an optional sign, point and exponent. Infinity and NaN,
/// which `float` also reads, are not a wait: they give none.
fn number(text: &str) -> Option<f64> {
    let read: f64 = text.parse().ok()?;
    read.is_finite().then_some(read)
}

/// The month names of an HTTP date, in order (RFC 9110, section 5.6.7).
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// The zones an HTTP date may name, and each one's offset from UTC in
/// minutes: `GMT`, which RFC 9110 writes, and those Python's
/// `email.utils.parsedate_tz` reads, which R2 calls (RFC 5322, section
/// 4.3).
const ZONES: [(&str, i64); 12] = [
    ("gmt", 0),
    ("ut", 0),
    ("utc", 0),
    ("z", 0),
    ("est", -5 * 60),
    ("edt", -4 * 60),
    ("cst", -6 * 60),
    ("cdt", -5 * 60),
    ("mst", -7 * 60),
    ("mdt", -6 * 60),
    ("pst", -8 * 60),
    ("pdt", -7 * 60),
];

/// The names of the days, which a date may begin with and which say
/// nothing of its time.
const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// The time `text` names, in Unix seconds, read as RFC 9110, section
/// 5.6.7, says a recipient reads an HTTP date: the IMF fixed date (`Sun, 06
/// Nov 1994 08:49:37 GMT`), RFC 850's (`Sunday, 06-Nov-94 08:49:37 GMT`)
/// and asctime's (`Sun Nov  6 08:49:37 1994`); and loosely, as R2's
/// `parsedate_tz` reads it, with a numeric zone (`+0100`) or one of
/// [`ZONES`]. A two-digit year is in 1969 to 2068, as `parsedate_tz` has
/// it. None when it is not such a date.
fn http_date(text: &str) -> Option<i64> {
    let mut words: Vec<String> = Vec::new();
    for word in text.split([' ', ',']).filter(|word| !word.is_empty()) {
        // RFC 850 writes the day, month and year as one word, by `-`.
        let parts: Vec<&str> = word.split('-').collect();
        if parts.len() == 3 && parts.iter().all(|part| !part.is_empty()) {
            words.extend(parts.iter().map(|part| (*part).to_string()));
        } else {
            words.push(word.to_string());
        }
    }
    let (mut month, mut time, mut zone) = (None, None, 0);
    let mut numbers = Vec::new();
    for word in &words {
        let lower = word.to_ascii_lowercase();
        if word.contains(':') {
            time = Some(clock(word)?);
        } else if word.bytes().all(|byte| byte.is_ascii_digit()) {
            numbers.push(word.parse::<i64>().ok()?);
        } else if let Some(at) = MONTHS.iter().position(|name| lower.starts_with(name)) {
            month = Some(i64::try_from(at).ok()? + 1);
        } else if let Some((_, offset)) = ZONES.iter().find(|(name, _)| *name == lower) {
            zone = *offset;
        } else if let Some(offset) = numeric_zone(word) {
            zone = offset;
        } else if !DAYS.iter().any(|day| lower.starts_with(day)) {
            return None;
        }
    }
    let [day, year] = numbers[..] else {
        return None;
    };
    let year = match year {
        0..=68 => year + 2000,
        69..=99 => year + 1900,
        _ => year,
    };
    let month = month?;
    let (hour, minute, second) = time?;
    if !(1..=days_in(year, month)).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second - zone * 60)
}

/// `HH:MM:SS`, or `HH:MM`, as hours, minutes and seconds in range; a
/// second of 60 for a leap second.
fn clock(word: &str) -> Option<(i64, i64, i64)> {
    let parts: Vec<i64> = word
        .split(':')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    let (hour, minute, second) = match parts[..] {
        [hour, minute] => (hour, minute, 0),
        [hour, minute, second] => (hour, minute, second),
        _ => return None,
    };
    ((0..24).contains(&hour) && (0..60).contains(&minute) && (0..=60).contains(&second))
        .then_some((hour, minute, second))
}

/// A zone written `+hhmm` or `-hhmm`, as minutes east of UTC.
fn numeric_zone(word: &str) -> Option<i64> {
    let (sign, digits) = match word.as_bytes().first()? {
        b'+' => (1, word.get(1..)?),
        b'-' => (-1, word.get(1..)?),
        _ => return None,
    };
    if digits.len() != 4 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let hours: i64 = digits.get(..2)?.parse().ok()?;
    let minutes: i64 = digits.get(2..)?.parse().ok()?;
    Some(sign * (hours * 60 + minutes))
}

/// How many days `month` of `year` has, in the Gregorian calendar.
const fn days_in(year: i64, month: i64) -> i64 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

/// The days from 1970-01-01 to `year`-`month`-`day`, in the proleptic
/// Gregorian calendar: Howard Hinnant's `days_from_civil`.
const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_era_days = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_era_days - 719_468
}

#[cfg(test)]
mod tests;
