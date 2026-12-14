// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
fn two(s: &str) -> Option<i64> {
    if s.len() == 2 && s.bytes().all(|x| x.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}
fn zone(s: &str) -> bool {
    if matches!(s, "" | "Z") {
        return true;
    }
    if s.len() != 6 || !s.starts_with(['+', '-']) {
        return false;
    }
    let Some((h, m)) = s[1..].split_once(':') else {
        return false;
    };
    matches!(
        (two(h), two(m)),
        (Some(0..=13), Some(0..=59)) | (Some(14), Some(0))
    )
}
pub fn valid_time(s: &str) -> bool {
    let Some(hms) = s.get(..8) else { return false };
    let mut parts = hms.split(':').filter_map(two);
    let (Some(h), Some(m), Some(sec)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let mut tail = &s[8..];
    let mut frac = "";
    if let Some(rest) = tail.strip_prefix('.') {
        let n = rest.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 {
            return false;
        }
        (frac, tail) = rest.split_at(n);
    }
    zone(tail)
        && m < 60
        && sec < 60
        && (h < 24 || h == 24 && m == 0 && sec == 0 && frac.bytes().all(|b| b == b'0'))
}
fn month_days(y: i64, m: i64) -> i64 {
    match m {
        2 => 28 + i64::from(y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
pub fn date(s: &str) -> Option<(i64, i64, i64)> {
    let s = s.trim();
    let y = s.get(..4)?;
    if !y.bytes().all(|b| b.is_ascii_digit())
        || s.get(4..5)? != "-"
        || s.get(7..8)? != "-"
        || !zone(s.get(10..)?)
    {
        return None;
    }
    let (y, m, d) = (y.parse().ok()?, two(s.get(5..7)?)?, two(s.get(8..10)?)?);
    (y != 0 && (1..=12).contains(&m) && (1..=month_days(y, m)).contains(&d)).then_some((y, m, d))
}

// Days since 0001-01-01 in the proleptic Gregorian calendar, implicit timezone UTC.
const DAY: i64 = 86400;
fn jan1(y: i64) -> i64 {
    let n = y - 1;
    n * 365 + n / 4 - n / 100 + n / 400
}
fn days(y: i64, m: i64, d: i64) -> i64 {
    jan1(y) + (1..m).map(|i| month_days(y, i)).sum::<i64>() + d - 1
}
fn civil(n: i64) -> Option<(i64, i64, i64)> {
    if !(0..jan1(10000)).contains(&n) {
        return None;
    }
    let (mut y, mut hi) = (1, 10000);
    while y + 1 < hi {
        let mid = (y + hi) / 2;
        if jan1(mid) <= n { y = mid } else { hi = mid }
    }
    let mut rem = n - jan1(y);
    let mut m = 1;
    while rem >= month_days(y, m) {
        rem -= month_days(y, m);
        m += 1
    }
    Some((y, m, rem + 1))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Temporal {
    Calendar {
        local: i64,
        offset: Option<i64>,
        time: bool,
    },
    Seconds(i64),
    Months(i64),
}
fn offset(s: &str) -> Option<Option<i64>> {
    if !zone(s) {
        return None;
    }
    Some(match s {
        "" => None,
        "Z" => Some(0),
        _ => Some(
            (if s.starts_with('-') { -1 } else { 1 })
                * (two(&s[1..3])? * 3600 + two(&s[4..])? * 60),
        ),
    })
}
fn duration(src: &str, months: bool) -> Option<i64> {
    let neg = src.starts_with('-');
    let mut s = src.strip_prefix('-').unwrap_or(src).strip_prefix('P')?;
    let mut value = 0i64;
    let mut time = false;
    let mut last = 0;
    while !s.is_empty() {
        if !time && !months && s.starts_with('T') {
            time = true;
            s = &s[1..];
            if s.is_empty() {
                return None;
            }
        }
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        let v: i64 = s[..n].parse().ok()?;
        let (seq, k) = match (months, time, *s.as_bytes().get(n)?) {
            (true, false, b'Y') => (1, 12),
            (true, false, b'M') => (2, 1),
            (false, false, b'D') => (1, DAY),
            (false, true, b'H') => (2, 3600),
            (false, true, b'M') => (3, 60),
            (false, true, b'S') => (4, 1),
            _ => return None,
        };
        if seq <= last {
            return None;
        }
        last = seq;
        value = value.checked_add(v.checked_mul(k)?)?;
        s = &s[n + 1..]
    }
    (last > 0).then_some(if neg { -value } else { value })
}
impl Temporal {
    fn calendar(local: i64, offset: Option<i64>, time: bool) -> Option<Self> {
        civil(local.div_euclid(DAY))?;
        Some(Self::Calendar {
            local: if time {
                local
            } else {
                local.div_euclid(DAY) * DAY
            },
            offset,
            time,
        })
    }
    pub fn parse(kind: &str, s: &str) -> Option<Self> {
        let s = s.trim();
        match kind {
            "date" => {
                let (y, m, d) = date(s)?;
                Self::calendar(days(y, m, d) * DAY, offset(&s[10..])?, false)
            }
            "dateTime" => {
                let (d, t) = s.split_once('T')?;
                if !valid_time(t) || t.contains('.') || d.len() != 10 {
                    return None;
                }
                let (y, m, d) = date(d)?;
                Self::calendar(
                    days(y, m, d) * DAY
                        + two(&t[..2])? * 3600
                        + two(&t[3..5])? * 60
                        + two(&t[6..8])?,
                    offset(&t[8..])?,
                    true,
                )
            }
            "yearMonthDuration" => Some(Self::Months(duration(s, true)?)),
            "dayTimeDuration" => Some(Self::Seconds(duration(s, false)?)),
            _ => None,
        }
    }
    pub fn from_epoch(seconds: i64, time: bool) -> Option<Self> {
        Self::calendar(seconds.checked_add(jan1(1970) * DAY)?, Some(0), time)
    }
    pub fn as_date(self) -> Option<Self> {
        if let Self::Calendar { local, offset, .. } = self {
            Self::calendar(local, offset, false)
        } else {
            None
        }
    }
    pub fn zone(self, new: Option<i64>) -> Option<Self> {
        if new.is_some_and(|n| !(-50400..=50400).contains(&n) || n % 60 != 0) {
            return None;
        }
        if let Self::Calendar {
            local,
            offset,
            time,
        } = self
        {
            let diff = match (offset, new) {
                (Some(a), Some(b)) => b - a,
                _ => 0,
            };
            Self::calendar(local + diff, new, time)
        } else {
            None
        }
    }
    pub fn difference(self, other: Self) -> Option<Self> {
        match (self, other) {
            (
                Self::Calendar {
                    local: a,
                    offset: x,
                    time: t,
                },
                Self::Calendar {
                    local: b,
                    offset: y,
                    time: u,
                },
            ) if t == u => Some(Self::Seconds(a - x.unwrap_or(0) - b + y.unwrap_or(0))),
            (Self::Seconds(a), Self::Seconds(b)) => Some(Self::Seconds(a.checked_sub(b)?)),
            (Self::Months(a), Self::Months(b)) => Some(Self::Months(a.checked_sub(b)?)),
            _ => None,
        }
    }
    pub fn add_duration(self, d: Self, sign: i64) -> Option<Self> {
        match (self, d) {
            (
                Self::Calendar {
                    local,
                    offset,
                    time,
                },
                Self::Seconds(n),
            ) => Self::calendar(local.checked_add(n.checked_mul(sign)?)?, offset, time),
            (
                Self::Calendar {
                    local,
                    offset,
                    time,
                },
                Self::Months(n),
            ) => {
                let (y, m, d) = civil(local.div_euclid(DAY))?;
                let index = (y * 12 + m - 1).checked_add(n.checked_mul(sign)?)?;
                let (y, m) = (index.div_euclid(12), index.rem_euclid(12) + 1);
                if !(1..=9999).contains(&y) {
                    return None;
                }
                Self::calendar(
                    days(y, m, d.min(month_days(y, m))) * DAY + local.rem_euclid(DAY),
                    offset,
                    time,
                )
            }
            (Self::Seconds(a), Self::Seconds(b)) => {
                Some(Self::Seconds(a.checked_add(b.checked_mul(sign)?)?))
            }
            (Self::Months(a), Self::Months(b)) => {
                Some(Self::Months(a.checked_add(b.checked_mul(sign)?)?))
            }
            _ => None,
        }
    }
    pub fn lexical(self) -> String {
        match self {
            Self::Calendar {
                local,
                offset,
                time,
            } => {
                let Some((y, m, d)) = civil(local.div_euclid(DAY)) else {
                    return String::new();
                };
                let mut s = format!("{y:04}-{m:02}-{d:02}");
                if time {
                    s.push_str(&format!(
                        "T{:02}:{:02}:{:02}",
                        local / 3600 % 24,
                        local / 60 % 60,
                        local % 60
                    ))
                }
                if let Some(z) = offset {
                    if z == 0 {
                        s.push('Z')
                    } else {
                        s.push_str(&format!(
                            "{}{:02}:{:02}",
                            if z < 0 { '-' } else { '+' },
                            z.abs() / 3600,
                            z.abs() / 60 % 60
                        ))
                    }
                }
                s
            }
            Self::Seconds(n) | Self::Months(n) => {
                let mut s = String::from(if n < 0 { "-P" } else { "P" });
                let v = n.unsigned_abs();
                if matches!(self, Self::Months(_)) {
                    if v >= 12 {
                        s.push_str(&format!("{}Y", v / 12))
                    }
                    if v % 12 != 0 || v == 0 {
                        s.push_str(&format!("{}M", v % 12))
                    }
                } else {
                    if v >= 86400 {
                        s.push_str(&format!("{}D", v / 86400))
                    }
                    if v % 86400 != 0 || v == 0 {
                        s.push('T');
                        if v / 3600 % 24 != 0 {
                            s.push_str(&format!("{}H", v / 3600 % 24))
                        }
                        if v / 60 % 60 != 0 {
                            s.push_str(&format!("{}M", v / 60 % 60))
                        }
                        if v % 60 != 0 || v == 0 {
                            s.push_str(&format!("{}S", v % 60))
                        }
                    }
                }
                s
            }
        }
    }
}
