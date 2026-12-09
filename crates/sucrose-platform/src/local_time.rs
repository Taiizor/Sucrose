//! A time of day as text in the local time zone (the Theme Review dialog's Creation and Modification rows).
//!
//! Windows asks the OS for the time zone and the date and time pattern of the user's locale, as the legacy app did with the
//! current culture. Another OS has no call here yet: the time is shown in UTC and says so, never as if it were local.

use std::time::{SystemTime, UNIX_EPOCH};

/// The time `time` as text in the user's time zone and date format, or `None` for a time the OS cannot show (before 1601, or
/// a failed call). Another OS than Windows shows UTC with the suffix " UTC".
#[must_use]
pub fn local_date_time(time: SystemTime) -> Option<String> {
    let seconds = match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_secs()).ok()?,
        Err(before) => -i64::try_from(before.duration().as_secs()).ok()?,
    };
    imp(seconds)
}

/// A calendar time of day in the user's time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalStamp {
    /// The year.
    pub year: u16,
    /// The month, 1 to 12.
    pub month: u8,
    /// The day of the month, 1 to 31.
    pub day: u8,
    /// The hour, 0 to 23.
    pub hour: u8,
    /// The minute, 0 to 59.
    pub minute: u8,
    /// The second, 0 to 59.
    pub second: u8,
}

/// The time `time` as a calendar stamp in the user's time zone (the name of a log bundle, as the legacy tray's
/// `DateTime.Now`), or `None` for a time the OS cannot show. Another OS than Windows gives the UTC stamp.
#[must_use]
pub fn local_stamp(time: SystemTime) -> Option<LocalStamp> {
    let seconds = match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_secs()).ok()?,
        Err(before) => -i64::try_from(before.duration().as_secs()).ok()?,
    };
    stamp_imp(seconds)
}

#[cfg(target_os = "windows")]
fn stamp_imp(seconds: i64) -> Option<LocalStamp> {
    let local = local_system_time(seconds)?;
    Some(LocalStamp {
        year: local.wYear,
        month: u8::try_from(local.wMonth).ok()?,
        day: u8::try_from(local.wDay).ok()?,
        hour: u8::try_from(local.wHour).ok()?,
        minute: u8::try_from(local.wMinute).ok()?,
        second: u8::try_from(local.wSecond).ok()?,
    })
}

#[cfg(not(target_os = "windows"))]
fn stamp_imp(seconds: i64) -> Option<LocalStamp> {
    Some(utc_stamp(seconds))
}

#[cfg(target_os = "windows")]
fn imp(seconds: i64) -> Option<String> {
    windows_text(seconds)
}

#[cfg(not(target_os = "windows"))]
fn imp(seconds: i64) -> Option<String> {
    Some(format!("{} UTC", utc_text(seconds)))
}

/// `seconds` since 1970-01-01 as "YYYY-MM-DD HH:MM" in UTC (the proleptic Gregorian calendar).
#[cfg(any(not(target_os = "windows"), test))]
fn utc_text(seconds: i64) -> String {
    let stamp = utc_stamp(seconds);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        stamp.year, stamp.month, stamp.day, stamp.hour, stamp.minute
    )
}

/// `seconds` since 1970-01-01 as a UTC calendar stamp (the proleptic Gregorian calendar; a year outside 0..=65535 reads 0).
#[cfg(any(not(target_os = "windows"), test))]
fn utc_stamp(seconds: i64) -> LocalStamp {
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let small = |value: i64| u8::try_from(value).unwrap_or(0);
    LocalStamp {
        year: u16::try_from(year).unwrap_or(0),
        month: small(month),
        day: small(day),
        hour: small(rest / 3_600),
        minute: small(rest % 3_600 / 60),
        second: small(rest % 60),
    }
}

/// `seconds` since 1970-01-01 as the local time of the user's time zone.
#[cfg(target_os = "windows")]
fn local_system_time(seconds: i64) -> Option<windows::Win32::Foundation::SYSTEMTIME> {
    use windows::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };

    // 100 ns ticks from 1601-01-01 to 1970-01-01.
    const EPOCH_TICKS: i64 = 116_444_736_000_000_000;
    let ticks = u64::try_from(seconds.checked_mul(10_000_000)?.checked_add(EPOCH_TICKS)?).ok()?;
    let file_time = FILETIME {
        // The low and high halves of the tick count; the casts keep the 32 bits each holds.
        dwLowDateTime: (ticks & 0xFFFF_FFFF) as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut universal = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: both pointers name live, writable structs of the right type for the call, which only fills them.
    unsafe {
        FileTimeToSystemTime(&file_time, &mut universal).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &universal, &mut local).ok()?;
    }
    Some(local)
}

#[cfg(target_os = "windows")]
fn windows_text(seconds: i64) -> Option<String> {
    use windows::{
        Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS},
        core::PCWSTR,
    };

    let local = local_system_time(seconds)?;
    let mut date = [0_u16; 80];
    let mut clock = [0_u16; 80];
    // SAFETY: `local` is a live SYSTEMTIME; the null locale name means the user's default locale; each buffer is a live,
    // writable slice whose length the call is given, and the call keeps no pointer.
    let (date_len, clock_len) = unsafe {
        (
            GetDateFormatEx(
                PCWSTR::null(),
                DATE_SHORTDATE,
                Some(&local),
                PCWSTR::null(),
                Some(&mut date),
                PCWSTR::null(),
            ),
            GetTimeFormatEx(
                PCWSTR::null(),
                TIME_NOSECONDS,
                Some(&local),
                PCWSTR::null(),
                Some(&mut clock),
            ),
        )
    };
    // The counts include the terminating zero; zero is a failed call.
    let (date_len, clock_len) = (usize::try_from(date_len).ok()?, usize::try_from(clock_len).ok()?);
    if date_len < 2 || clock_len < 2 {
        return None;
    }
    let date = String::from_utf16_lossy(&date[..date_len - 1]);
    let clock = String::from_utf16_lossy(&clock[..clock_len - 1]);
    Some(format!("{date} {clock}"))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::{local_date_time, local_stamp, utc_stamp, utc_text};

    #[test]
    fn utc_text_is_the_civil_date_and_time() {
        assert_eq!(utc_text(0), "1970-01-01 00:00");
        assert_eq!(utc_text(951_782_400 + 3_600 * 23 + 60 * 59 + 59), "2000-02-29 23:59");
        assert_eq!(utc_text(1_796_689_920), "2026-12-08 00:32");
        assert_eq!(utc_text(-1), "1969-12-31 23:59");
        assert_eq!(utc_text(-86_400 * 365 - 86_400 * 366), "1968-01-01 00:00");
    }

    #[test]
    fn utc_stamp_is_the_civil_date_and_time_down_to_the_second() {
        let stamp = utc_stamp(951_782_400 + 3_600 * 23 + 60 * 59 + 59);

        assert_eq!(
            (
                stamp.year,
                stamp.month,
                stamp.day,
                stamp.hour,
                stamp.minute,
                stamp.second
            ),
            (2000, 2, 29, 23, 59, 59)
        );
    }

    #[test]
    fn a_local_stamp_has_a_valid_calendar_time() {
        let stamp = local_stamp(UNIX_EPOCH + Duration::from_secs(1_796_689_920)).expect("the OS shows it");

        assert!(stamp.year >= 2026, "{stamp:?}");
        assert!(
            (1..=12).contains(&stamp.month) && (1..=31).contains(&stamp.day),
            "{stamp:?}"
        );
        assert!(stamp.hour < 24 && stamp.minute < 60 && stamp.second < 60, "{stamp:?}");
    }

    #[test]
    fn a_time_of_today_has_a_text_with_its_digits() {
        let text = local_date_time(UNIX_EPOCH + Duration::from_secs(1_796_689_920)).expect("the OS shows it");
        assert!(text.chars().any(|c| c.is_ascii_digit()), "{text}");
        assert!(text.len() >= 8, "{text}");
    }

    #[test]
    fn a_time_before_the_epoch_has_a_text_where_the_os_can_show_it() {
        // Windows counts from 1601, so 1969 is fine there; the UTC fallback handles any year.
        let text = local_date_time(UNIX_EPOCH - Duration::from_secs(86_400)).expect("the OS shows it");
        assert!(text.chars().any(|c| c.is_ascii_digit()), "{text}");
    }
}
