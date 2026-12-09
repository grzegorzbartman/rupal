//! The subset of timelib's parsers that Drupal uses: ISO-like time strings
//! for `new DateTime($time)` and `DateTime::createFromFormat()`.

use super::calendar::{MICROS, Wall, days_from_civil};
use super::{Micros, Zone, days_in_month, named_zone, wall_time};

/// PHP `intval()` of a string: the leading integer (saturating).
pub(crate) fn leading_int(s: &[u8]) -> i64 {
    let ws = s
        .iter()
        .take_while(|b| matches!(**b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
        .count();
    let rest = &s[ws..];
    let (neg, digits) = match rest.first() {
        Some(b'-') => (true, &rest[1..]),
        Some(b'+') => (false, &rest[1..]),
        _ => (false, rest),
    };
    let mut n: i64 = 0;
    for b in digits.iter().take_while(|b| b.is_ascii_digit()) {
        n = n.saturating_mul(10).saturating_add(i64::from(b - b'0'));
    }
    if neg { -n } else { n }
}

/// `[+-]hh[:]mm` or `[+-]hh` at the start: (offset seconds, bytes read).
pub(crate) fn parse_offset(s: &[u8]) -> Option<(i32, usize)> {
    let sign = match s.first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits = |from: usize, n: usize| -> Option<i32> {
        let d = s.get(from..from + n)?;
        d.iter()
            .all(u8::is_ascii_digit)
            .then(|| d.iter().fold(0i32, |a, b| a * 10 + i32::from(b - b'0')))
    };
    let h = digits(1, 2)?;
    if s.get(3) == Some(&b':') {
        let m = digits(4, 2)?;
        return Some((sign * (h * 3600 + m * 60), 6));
    }
    if let Some(m) = digits(3, 2) {
        return Some((sign * (h * 3600 + m * 60), 5));
    }
    Some((sign * h * 3600, 3))
}

/// Reads up to `max` digits.
fn digits(s: &[u8], pos: &mut usize, max: usize) -> Option<(i64, usize)> {
    let len = s[*pos..]
        .iter()
        .take(max)
        .take_while(|b| b.is_ascii_digit())
        .count();
    if len == 0 {
        return None;
    }
    let v = s[*pos..*pos + len]
        .iter()
        .fold(0i64, |a, b| a * 10 + i64::from(b - b'0'));
    *pos += len;
    Some((v, len))
}

/// Builds a local wall time with timelib's overflow rules (month 13 is
/// January of the next year, day 0 the last day of the previous month,
/// hour 24 the next day, ...). `None` on overflow.
pub(crate) fn rollover(y: i64, m: i64, d: i64, h: i64, i: i64, s: i64, us: i64) -> Option<Wall> {
    let y = y.checked_add((m - 1).div_euclid(12))?;
    // Far beyond what the parsers read (4-digit years); avoids overflow.
    if y.unsigned_abs() > 100_000_000 {
        return None;
    }
    let m = u32::try_from((m - 1).rem_euclid(12) + 1).ok()?;
    // Wall time has no DST: a day is 86400 seconds.
    let secs = days_from_civil(y, m, 1)
        .checked_add(d - 1)?
        .checked_mul(86_400)?
        .checked_add(h.checked_mul(3600)?)?
        .checked_add(i.checked_mul(60)?)?
        .checked_add(s)?;
    let t = secs.checked_mul(MICROS)?.checked_add(us)?;
    Some(Wall::from_micros(t))
}

/// `new DateTime($time, $zone)` for the strings Drupal produces:
/// `''`/`now`, `@<timestamp>`, `Y-m-d`, `Y-m-d H:i[:s]`, `Y-m-d\TH:i[:s]`.
///
/// Returns the UTC time, the zone (`@` sets `+00:00`) and whether timelib
/// warns ("The date is invalid."). `Err` holds the error messages.
pub(super) fn parse_time_string(
    time: &str,
    zone: Zone,
    now: Micros,
) -> Result<(Micros, Zone, bool), Vec<String>> {
    let unsupported = || vec!["Unexpected character".to_owned()];
    let t = time.trim_matches(|c| c == ' ' || c == '\t');
    if t.is_empty() || t.eq_ignore_ascii_case("now") {
        return Ok((now, zone, false));
    }
    let b = t.as_bytes();
    if let Some(rest) = t.strip_prefix('@') {
        let ts: i64 = rest.parse().map_err(|_| unsupported())?;
        let utc = ts.checked_mul(MICROS).ok_or_else(unsupported)?;
        return Ok((utc, Zone::Offset(0), false));
    }
    let mut p = 0;
    let (y, ylen) = digits(b, &mut p, 4).ok_or_else(unsupported)?;
    if ylen != 4 || b.get(p) != Some(&b'-') {
        return Err(unsupported());
    }
    p += 1;
    let (m, _) = digits(b, &mut p, 2).ok_or_else(unsupported)?;
    if b.get(p) != Some(&b'-') || !(1..=12).contains(&m) {
        return Err(unsupported());
    }
    p += 1;
    let (d, _) = digits(b, &mut p, 2).ok_or_else(unsupported)?;
    if d > 31 {
        return Err(unsupported());
    }
    let (mut h, mut i, mut s) = (0, 0, 0);
    if p < b.len() {
        if b[p] != b' ' && b[p] != b'T' && b[p] != b't' {
            return Err(unsupported());
        }
        p += 1;
        h = digits(b, &mut p, 2).ok_or_else(unsupported)?.0;
        if b.get(p) != Some(&b':') {
            return Err(unsupported());
        }
        p += 1;
        let (mi, ilen) = digits(b, &mut p, 2).ok_or_else(unsupported)?;
        i = mi;
        if ilen != 2 || h > 24 || i > 59 {
            return Err(unsupported());
        }
        if b.get(p) == Some(&b':') {
            p += 1;
            let (sec, slen) = digits(b, &mut p, 2).ok_or_else(unsupported)?;
            if slen != 2 || sec > 60 {
                return Err(unsupported());
            }
            s = sec;
        }
        if p != b.len() {
            return Err(unsupported());
        }
    }
    let invalid_date = d < 1 || d > i64::from(days_in_month(y, m as u32));
    let invalid_time = h > 23 || s > 59;
    let local = rollover(y, m, d, h, i, s, 0).ok_or_else(unsupported)?;
    let utc = zone.utc_of(local).ok_or_else(unsupported)?;
    Ok((utc, zone, invalid_date || invalid_time))
}

const MONTH_NAMES: [(&str, u32); 37] = [
    ("jan", 1),
    ("feb", 2),
    ("mar", 3),
    ("apr", 4),
    ("may", 5),
    ("jun", 6),
    ("jul", 7),
    ("aug", 8),
    ("sep", 9),
    ("sept", 9),
    ("oct", 10),
    ("nov", 11),
    ("dec", 12),
    ("january", 1),
    ("february", 2),
    ("march", 3),
    ("april", 4),
    ("june", 6),
    ("july", 7),
    ("august", 8),
    ("september", 9),
    ("october", 10),
    ("november", 11),
    ("december", 12),
    ("i", 1),
    ("ii", 2),
    ("iii", 3),
    ("iv", 4),
    ("v", 5),
    ("vi", 6),
    ("vii", 7),
    ("viii", 8),
    ("ix", 9),
    ("x", 10),
    ("xi", 11),
    ("xii", 12),
    ("may", 5),
];

const DAY_NAMES: [(&str, u32); 18] = [
    ("mon", 1),
    ("monday", 1),
    ("tue", 2),
    ("tues", 2),
    ("tuesday", 2),
    ("wed", 3),
    ("wednes", 3),
    ("wednesday", 3),
    ("thu", 4),
    ("thur", 4),
    ("thurs", 4),
    ("thursday", 4),
    ("fri", 5),
    ("friday", 5),
    ("sat", 6),
    ("saturday", 6),
    ("sun", 0),
    ("sunday", 0),
];

fn word(s: &[u8], pos: &mut usize) -> String {
    let len = s[*pos..]
        .iter()
        .take_while(|b| b.is_ascii_alphabetic())
        .count();
    let w = String::from_utf8_lossy(&s[*pos..*pos + len]).to_ascii_lowercase();
    *pos += len;
    w
}

/// `DateTime::createFromFormat($format, $time, $zone)` for the common
/// format characters (`d j D l S m n M F y Y a A g G h H i s u v U e T O P
/// p ! | \`, separators and literals). `None` is PHP's `FALSE` (a parse
/// error); out-of-range values roll over like PHP (a warning, not an error).
pub(super) fn create_from_format(
    format: &str,
    time: &str,
    zone: Zone,
    now: Micros,
) -> Option<(Micros, Zone)> {
    let f = format.as_bytes();
    let s = time.as_bytes();
    let (mut y, mut m, mut d) = (None::<i64>, None::<i64>, None::<i64>);
    let (mut h, mut i, mut sec, mut us) = (None::<i64>, None::<i64>, None::<i64>, None::<i64>);
    let mut meridian: Option<bool> = None;
    let mut weekday: Option<u32> = None;
    let mut timestamp: Option<i64> = None;
    let mut parsed_zone: Option<Zone> = None;
    let mut reset_all = false;
    let mut reset_unset = false;
    let mut p = 0;
    let mut fi = 0;
    while fi < f.len() {
        let c = f[fi];
        fi += 1;
        match c {
            b'd' | b'j' => d = Some(digits(s, &mut p, 2)?.0),
            b'm' | b'n' => m = Some(digits(s, &mut p, 2)?.0),
            b'Y' => y = Some(digits(s, &mut p, 4)?.0),
            b'y' => {
                let (v, _) = digits(s, &mut p, 2)?;
                y = Some(if v < 70 { v + 2000 } else { v + 1900 });
            }
            b'H' | b'G' => h = Some(digits(s, &mut p, 2)?.0),
            b'h' | b'g' => {
                let v = digits(s, &mut p, 2)?.0;
                if v > 12 {
                    return None;
                }
                h = Some(v);
            }
            b'i' => {
                let (v, len) = digits(s, &mut p, 2)?;
                if len != 2 {
                    return None;
                }
                i = Some(v);
            }
            b's' => {
                let (v, len) = digits(s, &mut p, 2)?;
                if len != 2 {
                    return None;
                }
                sec = Some(v);
            }
            b'u' => {
                let (v, len) = digits(s, &mut p, 6)?;
                us = Some(v * 10i64.pow(6 - len as u32));
            }
            b'v' => {
                let (v, len) = digits(s, &mut p, 3)?;
                if len != 3 {
                    return None;
                }
                us = Some(v * 1000);
            }
            b'a' | b'A' => {
                h?;
                let first = s.get(p)?.to_ascii_lowercase();
                if first != b'a' && first != b'p' {
                    return None;
                }
                p += 1;
                if s.get(p) == Some(&b'.') {
                    p += 1;
                }
                if s.get(p).map(u8::to_ascii_lowercase) != Some(b'm') {
                    return None;
                }
                p += 1;
                if s.get(p) == Some(&b'.') {
                    p += 1;
                }
                meridian = Some(first == b'p');
            }
            b'D' | b'l' => {
                let w = word(s, &mut p);
                let (_, n) = DAY_NAMES.iter().find(|(name, _)| *name == w)?;
                weekday = Some(*n);
            }
            b'S' => {
                let suffix = s.get(p..p + 2).map(|x| x.to_ascii_lowercase());
                if matches!(suffix.as_deref(), Some(b"st" | b"nd" | b"rd" | b"th")) {
                    p += 2;
                }
            }
            b'M' | b'F' => {
                let w = word(s, &mut p);
                let (_, n) = MONTH_NAMES.iter().find(|(name, _)| *name == w)?;
                m = Some(i64::from(*n));
            }
            b'U' => {
                let neg = s.get(p) == Some(&b'-');
                if neg || s.get(p) == Some(&b'+') {
                    p += 1;
                } else if !s.get(p).is_some_and(u8::is_ascii_digit) {
                    return None;
                }
                // timelib_get_signed_nr() skips other characters.
                p += s[p..].iter().take_while(|b| !b.is_ascii_digit()).count();
                let (v, _) = digits(s, &mut p, 20)?;
                timestamp = Some(if neg { -v } else { v });
                parsed_zone = Some(Zone::Offset(0));
            }
            b'e' | b'T' | b'O' | b'P' | b'p' => {
                if let Some((o, len)) = parse_offset(&s[p..]) {
                    p += len;
                    parsed_zone = Some(Zone::Offset(o));
                } else if matches!(s.get(p), Some(b'Z' | b'z'))
                    && !s.get(p + 1).is_some_and(u8::is_ascii_alphabetic)
                {
                    p += 1;
                    parsed_zone = Some(Zone::Offset(0));
                } else {
                    let len = s[p..]
                        .iter()
                        .take_while(|b| {
                            b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'+')
                        })
                        .count();
                    let name = std::str::from_utf8(&s[p..p + len]).ok()?;
                    let tz = named_zone(name)?;
                    p += len;
                    parsed_zone = Some(Zone::Named(tz));
                }
            }
            b'!' => {
                reset_all = true;
                (y, m, d, h, i, sec, us) = (None, None, None, None, None, None, None);
                timestamp = None;
                parsed_zone = None;
            }
            b'|' => reset_unset = true,
            // Format whitespace matches any run of spaces and tabs.
            b' ' | b'\t' => {
                p += s[p..]
                    .iter()
                    .take_while(|b| matches!(b, b' ' | b'\t'))
                    .count();
            }
            b'\\' => {
                let lit = *f.get(fi)?;
                fi += 1;
                if s.get(p) != Some(&lit) {
                    return None;
                }
                p += 1;
            }
            lit => {
                if s.get(p) != Some(&lit) {
                    return None;
                }
                p += 1;
            }
        }
    }
    if p < s.len() {
        // "Trailing data".
        return None;
    }
    let zone = parsed_zone.unwrap_or(zone);
    if let Some(ts) = timestamp {
        return Some((ts.checked_mul(MICROS)?, zone));
    }
    if let (Some(hour), Some(pm)) = (h, meridian) {
        h = Some(match (hour, pm) {
            (12, false) => 0,
            (hh, true) if hh != 12 => hh + 12,
            (hh, _) => hh,
        });
    }
    // Unset time fields are 0 when any time field is set.
    if h.is_some() || i.is_some() || sec.is_some() || us.is_some() {
        h = h.or(Some(0));
        i = i.or(Some(0));
        sec = sec.or(Some(0));
        us = us.or(Some(0));
    }
    let (fy, fm, fd, fh, fi_, fs) = if reset_all || reset_unset {
        (1970, 1, 1, 0, 0, 0)
    } else {
        let now_local = wall_time(now, zone.info(now).offset)?;
        (
            now_local.year,
            i64::from(now_local.month),
            i64::from(now_local.day),
            i64::from(now_local.hour),
            i64::from(now_local.minute),
            i64::from(now_local.second),
        )
    };
    let mut local = rollover(
        y.unwrap_or(fy),
        m.unwrap_or(fm),
        d.unwrap_or(fd),
        h.unwrap_or(fh),
        i.unwrap_or(fi_),
        sec.unwrap_or(fs),
        us.unwrap_or(0),
    )?;
    if let Some(wd) = weekday {
        // A day name moves the date forward to that weekday.
        let ahead = (wd + 7 - local.weekday_from_sunday()) % 7;
        let t = local
            .to_micros()?
            .checked_add(i64::from(ahead) * 86_400 * MICROS)?;
        local = Wall::from_micros(t);
    }
    Some((zone.utc_of(local)?, zone))
}
