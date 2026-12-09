//! PHP `DateTime::format()` / `date()` format characters.

use super::calendar::Wall;
use super::{LocalInfo, days_in_month, is_leap};

const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// `english_suffix()` of `php_date.c`.
fn english_suffix(day: u32) -> &'static str {
    if (10..=19).contains(&day) {
        return "th";
    }
    match day % 10 {
        1 => "st",
        2 => "nd",
        3 => "rd",
        _ => "th",
    }
}

fn offset_string(offset: i32, colon: bool) -> String {
    let sign = if offset < 0 { '-' } else { '+' };
    let a = offset.unsigned_abs();
    if colon {
        format!("{sign}{:02}:{:02}", a / 3600, (a % 3600) / 60)
    } else {
        format!("{sign}{:02}{:02}", a / 3600, (a % 3600) / 60)
    }
}

/// Formats `local` (the wall time) with PHP `date()` format characters.
pub(super) fn format(local: &Wall, info: &LocalInfo, timestamp: i64, fmt: &str) -> String {
    let mut out: Vec<u8> = Vec::with_capacity(fmt.len() * 2);
    let bytes = fmt.as_bytes();
    let mut i = 0;
    let y = local.year;
    let Wall {
        month,
        day,
        hour,
        minute,
        second,
        micro: micros,
        ..
    } = *local;
    let month_name = MONTHS[month as usize - 1];
    let day_name = DAYS[local.weekday_from_monday() as usize - 1];
    let (iso_year, iso_week) = local.iso_week();
    while i < bytes.len() {
        let c = bytes[i];
        let s: String = match c {
            b'd' => format!("{day:02}"),
            b'D' => day_name[..3].to_owned(),
            b'j' => day.to_string(),
            b'l' => day_name.to_owned(),
            b'N' => local.weekday_from_monday().to_string(),
            b'S' => english_suffix(day).to_owned(),
            b'w' => local.weekday_from_sunday().to_string(),
            b'z' => local.ordinal0().to_string(),
            b'W' => format!("{iso_week:02}"),
            b'F' => month_name.to_owned(),
            b'm' => format!("{month:02}"),
            b'M' => month_name[..3].to_owned(),
            b'n' => month.to_string(),
            b't' => days_in_month(y, month).to_string(),
            b'L' => u8::from(is_leap(y)).to_string(),
            b'o' => iso_year.to_string(),
            b'Y' => format!("{}{:04}", if y < 0 { "-" } else { "" }, y.unsigned_abs()),
            b'y' => format!("{:02}", y % 100),
            b'a' => (if hour >= 12 { "pm" } else { "am" }).to_owned(),
            b'A' => (if hour >= 12 { "PM" } else { "AM" }).to_owned(),
            b'B' => {
                let mut beat = ((timestamp % 86400) + 3600) * 10;
                if beat < 0 {
                    beat += 864_000;
                }
                format!("{:03}", (beat / 864) % 1000)
            }
            b'g' => (if hour % 12 == 0 { 12 } else { hour % 12 }).to_string(),
            b'G' => hour.to_string(),
            b'h' => format!("{:02}", if hour % 12 == 0 { 12 } else { hour % 12 }),
            b'H' => format!("{hour:02}"),
            b'i' => format!("{minute:02}"),
            b's' => format!("{second:02}"),
            b'u' => format!("{micros:06}"),
            b'v' => format!("{:03}", micros / 1000),
            b'e' => info.name.clone(),
            b'I' => u8::from(info.dst).to_string(),
            b'O' => offset_string(info.offset, false),
            b'P' => offset_string(info.offset, true),
            b'p' => {
                if matches!(info.abbr.as_str(), "UTC" | "Z" | "GMT+0000") {
                    "Z".to_owned()
                } else {
                    offset_string(info.offset, true)
                }
            }
            b'T' => info.abbr.clone(),
            b'Z' => info.offset.to_string(),
            b'U' => timestamp.to_string(),
            b'c' => format(local, info, timestamp, "Y-m-d\\TH:i:sP"),
            b'r' => format(local, info, timestamp, "D, d M Y H:i:s O"),
            b'\\' => {
                i += 1;
                // A trailing backslash outputs the string terminator (NUL).
                out.push(bytes.get(i).copied().unwrap_or(0));
                i += 1;
                continue;
            }
            other => {
                out.push(other);
                i += 1;
                continue;
            }
        };
        out.extend_from_slice(s.as_bytes());
        i += 1;
    }
    // Only ASCII bytes are inserted between the bytes of the format.
    String::from_utf8_lossy(&out).into_owned()
}
