//! Lectura de los cursores ISO-8601 admitidos por el backend anterior.

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeDelta, TimeZone, Utc};

pub(crate) fn parse_cursor(value: &str) -> Option<DateTime<Utc>> {
    let (date, after_date) = split_date(value)?;
    if after_date.is_empty() {
        return local_to_utc(date, 0, 0, 0, 0);
    }

    // datetime.fromisoformat acepta un carácter Unicode como separador.
    let body = after_date.get(after_date.chars().next()?.len_utf8()..)?;
    let (clock, offset) = body.split_at(body.find(['+', '-', 'Z']).unwrap_or(body.len()));
    let [hours, minutes, seconds, micros] = clock_parts(clock)?;
    if offset.is_empty() {
        return local_to_utc(date, hours, minutes, seconds, micros);
    }
    let timestamp = date.and_hms_micro_opt(hours, minutes, seconds, micros)?;
    timestamp
        .and_utc()
        .checked_sub_signed(parse_offset(offset)?)
}

fn split_date(value: &str) -> Option<(NaiveDate, &str)> {
    if !value.as_bytes().get(..4)?.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let (length, format, week_without_day) = match value.as_bytes() {
        [_, _, _, _, b'-', b'W', _, _, b'-', b'1'..=b'7', ..] => (10, "%G-W%V-%u", false),
        [_, _, _, _, b'W', _, _, b'1'..=b'7', ..] => (8, "%GW%V%u", false),
        [_, _, _, _, b'-', b'W', _, _, ..] => (8, "%G-W%V-%u", true),
        [_, _, _, _, b'W', _, _, ..] => (7, "%GW%V-%u", true),
        [_, _, _, _, b'-', _, _, b'-', _, _, ..] => (10, "%Y-%m-%d", false),
        _ => (8, "%Y%m%d", false),
    };
    let (date, rest) = value.split_at_checked(length)?;
    let parsed = if week_without_day {
        NaiveDate::parse_from_str(&format!("{date}-1"), format).ok()?
    } else {
        NaiveDate::parse_from_str(date, format).ok()?
    };
    (1..=9999)
        .contains(&parsed.year())
        .then_some((parsed, rest))
}

fn clock_parts(value: &str) -> Option<[u32; 4]> {
    let (whole, fraction) = value.split_once(['.', ',']).unwrap_or((value, "0"));
    let parts = match whole.as_bytes() {
        [_, _] => [whole.get(..2)?, "00", "00"],
        [_, _, _, _] => [whole.get(..2)?, whole.get(2..4)?, "00"],
        [_, _, b':', _, _] => [whole.get(..2)?, whole.get(3..5)?, "00"],
        [_, _, _, _, _, _] => [whole.get(..2)?, whole.get(2..4)?, whole.get(4..6)?],
        [_, _, b':', _, _, b':', _, _] => [whole.get(..2)?, whole.get(3..5)?, whole.get(6..8)?],
        _ => return None,
    };
    if fraction.is_empty()
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        || !parts
            .iter()
            .all(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    let [hours, minutes, seconds] = parts.map(str::parse::<u32>);
    let fraction = fraction.get(..fraction.len().min(6))?;
    let micros = fraction.parse::<u32>().ok()? * 10_u32.pow(6 - fraction.len() as u32);
    Some([hours.ok()?, minutes.ok()?, seconds.ok()?, micros])
}

fn parse_offset(offset: &str) -> Option<TimeDelta> {
    if offset == "Z" {
        return Some(TimeDelta::zero());
    }
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    let [hours, minutes, seconds, micros] = clock_parts(offset.get(1..)?)?;
    let seconds = i64::from(hours * 3600 + minutes * 60 + seconds);
    if seconds >= 86_400 {
        return None;
    }
    // Python treats offsets with a zero whole-second component as UTC.
    let micros = if seconds == 0 { 0 } else { i64::from(micros) };
    Some(TimeDelta::microseconds(
        sign * (seconds * 1_000_000 + micros),
    ))
}

fn local_to_utc(date: NaiveDate, h: u32, m: u32, s: u32, micros: u32) -> Option<DateTime<Utc>> {
    let local = date.and_hms_micro_opt(h, m, s, micros)?;
    if let Some(aware) = Local.from_local_datetime(&local).earliest() {
        return Some(aware.to_utc());
    }
    // asyncpg imputa la zona del proceso. Python usa el offset previo en el salto de primavera.
    let before = local.checked_sub_signed(TimeDelta::days(1))?;
    Local
        .offset_from_local_datetime(&before)
        .earliest()?
        .from_local_datetime(&local)
        .single()
        .map(|timestamp| timestamp.to_utc())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_legacy_iso_cursor_forms() {
        let expected = parse_cursor("2024-01-02T03:04:05.001234Z").unwrap();
        for value in [
            "2024-01-02T03:04:05.001234+00:00",
            "20240102T030405,001234+00",
            "2024-W01-2☃04:04:05.00123499+0100",
            "2024W012 03:04:15.501234+00:00:10.5",
        ] {
            assert_eq!(parse_cursor(value), Some(expected), "{value}");
        }
    }

    #[test]
    fn rejects_invalid_and_out_of_range_dates() {
        for value in [
            "2024-02-31",
            "2024-01-01T10:00:60Z",
            "2024-01-01T10:00:00+24:00",
            "0000-01-01",
            "not-a-date",
        ] {
            assert!(parse_cursor(value).is_none(), "{value}");
        }
    }
}
