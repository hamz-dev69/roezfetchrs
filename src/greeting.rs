//! Time-based greetings and local clock access.

/// Greeting phrase for a local hour (0-23).
///
/// 05:00-10:59 Good Morning | 11:00-14:59 Good Afternoon
/// 15:00-17:59 Good Day     | 18:00-04:59 Good Evening
pub fn time_greeting(hour: u32) -> &'static str {
    match hour {
        5..=10 => "Good Morning",
        11..=14 => "Good Afternoon",
        15..=17 => "Good Day",
        _ => "Good Evening",
    }
}

/// Full greeting line.
///
/// `setting == "auto"` gives "<time greeting>, <username>!".
/// Anything else is custom text; `{username}` and `{greeting}` are replaced.
pub fn build_greeting(username: &str, setting: &str, hour: u32) -> String {
    let base = time_greeting(hour);
    let text = setting.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("auto") {
        return format!("{}, {}!", base, username);
    }
    text.replace("{username}", username).replace("{greeting}", base)
}

/// Current local hour (0-23).
#[cfg(unix)]
pub fn local_hour() -> u32 {
    use std::os::raw::{c_char, c_int, c_long};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[repr(C)]
    #[allow(dead_code)]
    struct Tm {
        tm_sec: c_int,
        tm_min: c_int,
        tm_hour: c_int,
        tm_mday: c_int,
        tm_mon: c_int,
        tm_year: c_int,
        tm_wday: c_int,
        tm_yday: c_int,
        tm_isdst: c_int,
        tm_gmtoff: c_long,
        tm_zone: *const c_char,
    }

    extern "C" {
        fn localtime_r(timep: *const c_long, result: *mut Tm) -> *mut Tm;
    }

    let secs = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as c_long,
        Err(_) => 0,
    };
    // SAFETY: `Tm` matches the C `struct tm` layout on Linux and macOS; all-zero is a valid
    // value for it; `localtime_r` only writes into `tm`.
    unsafe {
        let mut tm: Tm = std::mem::zeroed();
        if localtime_r(&secs, &mut tm).is_null() {
            return utc_hour(secs as i64);
        }
        if (0..24).contains(&tm.tm_hour) {
            tm.tm_hour as u32
        } else {
            utc_hour(secs as i64)
        }
    }
}

#[cfg(windows)]
pub fn local_hour() -> u32 {
    #[repr(C)]
    #[allow(dead_code)]
    struct SystemTimeStruct {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(out: *mut SystemTimeStruct);
    }

    // SAFETY: the struct matches the Win32 SYSTEMTIME layout and is only written by the call.
    unsafe {
        let mut st: SystemTimeStruct = std::mem::zeroed();
        GetLocalTime(&mut st);
        (st.hour as u32).min(23)
    }
}

#[cfg(not(any(unix, windows)))]
pub fn local_hour() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => utc_hour(d.as_secs() as i64),
        Err(_) => 12,
    }
}

/// Hour of day (UTC) for a Unix timestamp; last-resort fallback.
fn utc_hour(secs: i64) -> u32 {
    (secs.rem_euclid(86_400) / 3_600) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_boundaries() {
        let cases = [
            (0, "Good Evening"),
            (4, "Good Evening"),
            (5, "Good Morning"),
            (10, "Good Morning"),
            (11, "Good Afternoon"),
            (14, "Good Afternoon"),
            (15, "Good Day"),
            (17, "Good Day"),
            (18, "Good Evening"),
            (23, "Good Evening"),
        ];
        for (hour, expected) in cases {
            assert_eq!(time_greeting(hour), expected, "hour {}", hour);
        }
    }

    #[test]
    fn auto_and_custom() {
        assert_eq!(build_greeting("ROEZ", "auto", 8), "Good Morning, ROEZ!");
        assert_eq!(build_greeting("ROEZ", "AUTO", 8), "Good Morning, ROEZ!");
        assert_eq!(build_greeting("ROEZ", "Welcome back, {username}!", 8), "Welcome back, ROEZ!");
        assert_eq!(build_greeting("ROEZ", "{greeting} {username}", 8), "Good Morning ROEZ");
        assert_eq!(build_greeting("ROEZ", "", 8), "Good Morning, ROEZ!");
        assert_eq!(build_greeting("ROEZ", "Hello there", 20), "Hello there");
    }

    #[test]
    fn local_hour_in_range() {
        assert!(local_hour() < 24);
    }

    #[test]
    fn utc_hour_fallback() {
        assert_eq!(utc_hour(0), 0);
        assert_eq!(utc_hour(3_600 * 13 + 59), 13);
        assert_eq!(utc_hour(86_400 * 5 + 3_600 * 23), 23);
        assert_eq!(utc_hour(-3_600), 23);
    }
}
