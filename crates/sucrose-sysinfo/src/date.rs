//! The Date group: the local time with the keys and value types of the legacy `Data.cs` `GetDateInfo`, which are those of
//! the .NET `DateTime.Now` it was built from: whole numbers for the parts, `State` true, `Kind` and `DayOfWeek` as the
//! text of their enum names (`$"{DateData.Kind}"`, `$"{DateData.DayOfWeek}"`). Windows gives the time with
//! `GetLocalTime`, macOS with `clock_gettime` and `localtime_r`, which follows a change of the clock or of the time zone
//! by the next reading.

use serde_json::{Value, json};

use crate::SysInfoError;

/// The parts of a local time, as the OS gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) struct LocalTime {
    pub year: u16,
    pub month: u16,
    /// 0 is Sunday, as for the Win32 `SYSTEMTIME` and the .NET `DayOfWeek`.
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub millisecond: u16,
}

/// The local time of the fields of a C `tm`, in the order year, month, weekday, day, hour, minute, second, with the
/// nanoseconds of the `timespec` it was made from.
#[cfg(any(target_os = "macos", test))]
fn of_tm(parts: [i32; 7], nanoseconds: i64) -> LocalTime {
    let [year, month, day_of_week, day, hour, minute, second] = parts;
    let field = |value: i64| u16::try_from(value).unwrap_or(0);
    LocalTime {
        year: field(i64::from(year) + 1900),
        month: field(i64::from(month) + 1),
        day_of_week: field(day_of_week.into()),
        day: field(day.into()),
        hour: field(hour.into()),
        minute: field(minute.into()),
        // A leap second reads as the last one of its minute, which is all `DateTime` holds.
        second: field(second.min(59).into()),
        millisecond: field((nanoseconds / 1_000_000).clamp(0, 999)),
    }
}

/// The name .NET gives a `DayOfWeek` value.
fn day_name(day_of_week: u16) -> &'static str {
    match day_of_week {
        0 => "Sunday",
        1 => "Monday",
        2 => "Tuesday",
        3 => "Wednesday",
        4 => "Thursday",
        5 => "Friday",
        _ => "Saturday",
    }
}

/// The day of the year, 1 for January 1st, as .NET's `DateTime.DayOfYear`.
fn day_of_year(year: u16, month: u16, day: u16) -> u16 {
    const BEFORE_MONTH: [u16; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let index = usize::from(month.clamp(1, 12) - 1);
    let extra = u16::from(leap && month > 2);
    BEFORE_MONTH[index] + extra + day
}

/// The legacy object of `time`: the keys in the order of `Data.cs`.
pub(crate) fn snapshot(time: &LocalTime) -> Value {
    json!({
        "Day": time.day,
        "Hour": time.hour,
        "Year": time.year,
        "Month": time.month,
        "State": true,
        "Minute": time.minute,
        "Second": time.second,
        // `DateTime.Now` is a local time.
        "Kind": "Local",
        "DayOfYear": day_of_year(time.year, time.month, time.day),
        "Millisecond": time.millisecond,
        "DayOfWeek": day_name(time.day_of_week),
    })
}

#[cfg(windows)]
fn local_time() -> Result<LocalTime, SysInfoError> {
    use windows::Win32::System::SystemInformation::GetLocalTime;

    // SAFETY: GetLocalTime has no preconditions and returns the SYSTEMTIME by value.
    let time = unsafe { GetLocalTime() };
    Ok(LocalTime {
        year: time.wYear,
        month: time.wMonth,
        day_of_week: time.wDayOfWeek,
        day: time.wDay,
        hour: time.wHour,
        minute: time.wMinute,
        second: time.wSecond,
        millisecond: time.wMilliseconds,
    })
}

#[cfg(target_os = "macos")]
fn local_time() -> Result<LocalTime, SysInfoError> {
    let failed = |call| SysInfoError::Os {
        call,
        message: std::io::Error::last_os_error().to_string(),
    };
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `now` is a valid out pointer.
    if unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut now) } != 0 {
        return Err(failed("clock_gettime"));
    }
    let mut parts = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: both pointers are valid; `localtime_r` writes the `tm` it is given and nothing else of ours.
    if unsafe { libc::localtime_r(&now.tv_sec, parts.as_mut_ptr()) }.is_null() {
        return Err(failed("localtime_r"));
    }
    // SAFETY: a `tm` holds integers and a pointer that may be null, so the zeroed memory the call wrote into is one.
    let tm = unsafe { parts.assume_init() };
    Ok(of_tm(
        [
            tm.tm_year, tm.tm_mon, tm.tm_wday, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec,
        ],
        now.tv_nsec,
    ))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn local_time() -> Result<LocalTime, SysInfoError> {
    Err(SysInfoError::Unsupported("the local time"))
}

/// The Date group for the current local time.
///
/// # Errors
/// [`SysInfoError::Os`] when the OS refuses the call, [`SysInfoError::Unsupported`] on an OS without a provider.
pub fn date_snapshot() -> Result<Value, SysInfoError> {
    Ok(snapshot(&local_time()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIME: LocalTime = LocalTime {
        year: 2026,
        month: 11,
        day_of_week: 4,
        day: 26,
        hour: 4,
        minute: 7,
        second: 9,
        millisecond: 120,
    };

    #[test]
    fn the_keys_come_in_the_legacy_order() {
        let value = snapshot(&TIME);

        let keys: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();

        assert_eq!(
            keys,
            [
                "Day",
                "Hour",
                "Year",
                "Month",
                "State",
                "Minute",
                "Second",
                "Kind",
                "DayOfYear",
                "Millisecond",
                "DayOfWeek"
            ]
        );
    }

    #[test]
    fn the_values_have_the_legacy_types() {
        let value = snapshot(&TIME);

        for key in [
            "Day",
            "Hour",
            "Year",
            "Month",
            "Minute",
            "Second",
            "DayOfYear",
            "Millisecond",
        ] {
            assert!(value[key].is_u64(), "{key} is a whole number: {}", value[key]);
        }
        assert_eq!(value["State"], true);
        assert_eq!(value["Kind"], "Local");
        assert_eq!(value["DayOfWeek"], "Thursday");
        assert_eq!(value["Day"], 26);
        assert_eq!(value["Millisecond"], 120);
        assert_eq!(
            value["DayOfYear"], 330,
            "2026 is not a leap year: 304 days before November + 26"
        );
    }

    #[test]
    fn a_tm_becomes_the_local_time() {
        // `tm` counts the years from 1900, the months from 0 and the weekdays from Sunday.
        let time = of_tm([126, 0, 0, 4, 13, 5, 9], 999_999_999);

        assert_eq!(
            time,
            LocalTime {
                year: 2026,
                month: 1,
                day_of_week: 0,
                day: 4,
                hour: 13,
                minute: 5,
                second: 9,
                millisecond: 999,
            }
        );
        assert_eq!(snapshot(&time)["DayOfWeek"], "Sunday");
        assert_eq!(of_tm([126, 11, 3, 31, 23, 59, 60], 0).second, 59, "a leap second");
    }

    /// The reading beside what Apple's own `date` prints for the zone this Mac is set to.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_date_is_the_clock_of_this_mac() {
        const DAY: i64 = 86_400;
        let value = date_snapshot().expect("the local time reads");
        let output = std::process::Command::new("/bin/date")
            .arg("+%Y %m %d %w %H %M %S")
            .output()
            .expect("date runs");
        let text = String::from_utf8(output.stdout).expect("date prints text");
        let tool: Vec<i64> = text
            .split_whitespace()
            .map(|part| part.parse().unwrap_or_else(|_| panic!("date prints numbers: {text}")))
            .collect();
        let [year, month, day, weekday, hour, minute, second] = tool[..] else {
            panic!("date prints seven numbers: {text}");
        };
        let ours = |key: &str| value[key].as_i64().unwrap_or_else(|| panic!("{key}: {value}"));
        let seconds = ours("Hour") * 3600 + ours("Minute") * 60 + ours("Second");
        let tool_seconds = hour * 3600 + minute * 60 + second;
        crate::report(format_args!(
            "macos system: date {}-{}-{} {}:{}:{} {}, date says {}",
            ours("Year"),
            ours("Month"),
            ours("Day"),
            ours("Hour"),
            ours("Minute"),
            ours("Second"),
            value["DayOfWeek"],
            text.trim()
        ));

        // `date` runs after the reading; the difference is taken around midnight.
        let later = (tool_seconds - seconds).rem_euclid(DAY);
        assert!(later <= 2, "the reading {value} is within 2 s of {text}");
        // Both sides of a midnight name different days, each rightly.
        if tool_seconds >= seconds {
            assert_eq!((ours("Year"), ours("Month"), ours("Day")), (year, month, day), "{text}");
            let names = [
                "Sunday",
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday",
            ];
            assert_eq!(value["DayOfWeek"], names[weekday as usize % 7], "{text}");
        }
    }

    #[test]
    fn the_day_of_the_year_counts_the_leap_day() {
        assert_eq!(day_of_year(2024, 1, 1), 1);
        assert_eq!(day_of_year(2024, 3, 1), 61);
        assert_eq!(day_of_year(2023, 3, 1), 60);
        assert_eq!(day_of_year(2024, 12, 31), 366);
        assert_eq!(day_of_year(1900, 3, 1), 60, "1900 is not a leap year");
        assert_eq!(day_of_year(2000, 3, 1), 61, "2000 is");
    }

    #[test]
    fn the_day_names_are_the_dotnet_names() {
        let names: Vec<&str> = (0..7).map(day_name).collect();

        assert_eq!(
            names,
            [
                "Sunday",
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday"
            ]
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_current_time_reads_on_windows() {
        let value = date_snapshot().expect("the local time reads");

        assert!(value["Year"].as_u64().is_some_and(|year| year >= 2026));
        assert_eq!(value["State"], true);
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn other_systems_report_the_provider_as_unsupported() {
        assert!(matches!(date_snapshot(), Err(SysInfoError::Unsupported(_))));
    }
}
