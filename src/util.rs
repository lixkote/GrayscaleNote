//! Small helpers: time (ColorNote uses "yyyy-MM-dd HH:mm:ss.SSS" in UTC), hex, random, uuid.

use std::time::{SystemTime, UNIX_EPOCH};

pub const ZERO_TIME: &str = "1970-01-01 00:00:00.000";

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

// Howard Hinnant's civil-from-days / days-from-civil
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

/// Broken-down time: (year, month, day, hour, min, sec, ms)
pub fn split_ms(ms: i64) -> (i64, u32, u32, u32, u32, u32, u32) {
    let secs = ms.div_euclid(1000);
    let milli = ms.rem_euclid(1000) as u32;
    let days = secs.div_euclid(86400);
    let sod = secs.rem_euclid(86400) as u32;
    let (y, m, d) = civil_from_days(days);
    (y, m, d, sod / 3600, sod % 3600 / 60, sod % 60, milli)
}

pub fn ms_to_cn(ms: i64) -> String {
    if ms <= 0 {
        return ZERO_TIME.to_string();
    }
    let (y, mo, d, h, mi, s, milli) = split_ms(ms);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}", y, mo, d, h, mi, s, milli)
}

pub fn cn_to_ms(s: &str) -> i64 {
    let s = s.trim();
    if s.len() < 19 {
        return 0;
    }
    let p = |a: usize, b: usize| s.get(a..b).and_then(|x| x.parse::<i64>().ok());
    let (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(se)) =
        (p(0, 4), p(5, 7), p(8, 10), p(11, 13), p(14, 16), p(17, 19))
    else {
        return 0;
    };
    let milli = p(20, 23).unwrap_or(0);
    (days_from_civil(y, mo as u32, d as u32) * 86400 + h * 3600 + mi * 60 + se) * 1000 + milli
}

/// Local timezone offset in seconds (best effort, no deps).
pub fn local_offset_secs() -> i64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime16 {
            w: [u16; 8],
        }
        #[repr(C)]
        struct Tzi {
            bias: i32,
            std_name: [u16; 32],
            std_date: SystemTime16,
            std_bias: i32,
            dl_name: [u16; 32],
            dl_date: SystemTime16,
            dl_bias: i32,
        }
        extern "system" {
            fn GetTimeZoneInformation(tz: *mut Tzi) -> u32;
        }
        unsafe {
            let mut tz: Tzi = std::mem::zeroed();
            let r = GetTimeZoneInformation(&mut tz);
            let bias = tz.bias + if r == 2 { tz.dl_bias } else { tz.std_bias };
            return -(bias as i64) * 60;
        }
    }
    #[cfg(not(windows))]
    {
        extern "C" {
            fn time(t: *mut i64) -> i64;
            fn localtime_r(t: *const i64, tm: *mut Tm) -> *mut Tm;
        }
        #[repr(C)]
        struct Tm {
            sec: i32,
            min: i32,
            hour: i32,
            mday: i32,
            mon: i32,
            year: i32,
            wday: i32,
            yday: i32,
            isdst: i32,
            gmtoff: std::os::raw::c_long,
            zone: *const std::os::raw::c_char,
        }
        unsafe {
            let mut t: i64 = 0;
            time(&mut t);
            let mut tm: Tm = std::mem::zeroed();
            if localtime_r(&t, &mut tm).is_null() {
                return 0;
            }
            tm.gmtoff as i64
        }
    }
}

pub fn fmt_local(ms: i64, with_time: bool) -> String {
    if ms <= 0 {
        return String::new();
    }
    let l = ms + local_offset_secs() * 1000;
    let (y, mo, d, h, mi, _, _) = split_ms(l);
    let (ny, nmo, nd, ..) = split_ms(now_ms() + local_offset_secs() * 1000);
    if with_time || (y, mo, d) == (ny, nmo, nd) {
        if (y, mo, d) == (ny, nmo, nd) {
            format!("{:02}:{:02}", h, mi)
        } else {
            format!("{:02}.{:02}.{} {:02}:{:02}", d, mo, y, h, mi)
        }
    } else if y == ny {
        format!("{:02}.{:02}", d, mo)
    } else {
        format!("{:02}.{:02}.{}", d, mo, y)
    }
}

pub fn hex_encode(b: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        s.push(H[(x >> 4) as usize] as char);
        s.push(H[(x & 15) as usize] as char);
    }
    s
}

pub fn hex_decode(s: &str) -> Vec<u8> {
    let s = s.trim();
    (0..s.len() / 2).filter_map(|i| u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()).collect()
}

pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    getrandom::getrandom(&mut v).expect("OS RNG unavailable");
    v
}

pub fn uuid_v4() -> String {
    let mut b = random_bytes(16);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex_encode(&b);
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn time_roundtrip() {
        assert_eq!(cn_to_ms("1970-01-01 00:00:00.000"), 0);
        let s = "2025-05-01 10:20:30.456";
        assert_eq!(ms_to_cn(cn_to_ms(s)), s);
        assert_eq!(cn_to_ms("2000-03-01 00:00:00.000"), 951868800000);
    }
}
