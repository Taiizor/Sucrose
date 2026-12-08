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
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        rest / 3_600,
        rest % 3_600 / 60
    )
}

#[cfg(target_os = "windows")]
fn windows_text(seconds: i64) -> Option<String> {
    use windows::{
        Win32::{
            Foundation::{FILETIME, SYSTEMTIME},
            Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS},
            System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
        },
        core::PCWSTR,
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

    use super::{local_date_time, utc_text};

    #[test]
    fn utc_text_is_the_civil_date_and_time() {
        assert_eq!(utc_text(0), "1970-01-01 00:00");
        assert_eq!(utc_text(951_782_400 + 3_600 * 23 + 60 * 59 + 59), "2000-02-29 23:59");
        assert_eq!(utc_text(1_796_689_920), "2026-12-08 00:32");
        assert_eq!(utc_text(-1), "1969-12-31 23:59");
        assert_eq!(utc_text(-86_400 * 365 - 86_400 * 366), "1968-01-01 00:00");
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
