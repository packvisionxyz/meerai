use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Weekday};
use jiff::tz::TimeZone;

const MAX_INTERVAL_MS: u64 = 365 * 24 * 60 * 60 * 1_000;
const MAX_CRON_SEARCH_DAYS: usize = 4 * 366;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScheduleSpec {
    IntervalMs(u64),
    Cron(CronSchedule),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CronSchedule {
    minutes: [bool; 60],
    hours: [bool; 24],
    dom: [bool; 32],
    months: [bool; 13],
    dow: [bool; 7],
    dom_wildcard: bool,
    dow_wildcard: bool,
}

pub fn parse_timezone(raw: &str) -> Result<TimeZone, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("timezone cannot be empty".to_string());
    }
    TimeZone::get(trimmed).map_err(|_| format!("unknown IANA timezone '{trimmed}'"))
}

impl ScheduleSpec {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("schedule spec cannot be empty".to_string());
        }
        if let Some(rest) = trimmed
            .strip_prefix("every ")
            .or_else(|| trimmed.strip_prefix("EVERY "))
        {
            return parse_interval(rest.trim()).map(Self::IntervalMs);
        }
        parse_cron(trimmed).map(Self::Cron)
    }

    pub fn next_after(&self, now_ms: u64) -> Option<u64> {
        self.next_after_in_tz(now_ms, None)
    }

    pub fn next_after_in_tz(&self, now_ms: u64, timezone: Option<&str>) -> Option<u64> {
        match self {
            Self::IntervalMs(interval_ms) => now_ms.checked_add(*interval_ms),
            Self::Cron(cron) => {
                let tz = match timezone.map(str::trim).filter(|s| !s.is_empty()) {
                    Some(raw) => parse_timezone(raw).ok()?,
                    None => TimeZone::UTC,
                };
                cron.next_after_in_tz(now_ms, &tz)
            }
        }
    }
}

fn parse_interval(raw: &str) -> Result<u64, String> {
    if raw.len() < 2 {
        return Err(format!("invalid interval '{raw}': expected <n><s|m|h>"));
    }
    let (digits, unit) = raw.split_at(raw.len() - 1);
    let count: u64 = digits
        .parse()
        .map_err(|_| format!("invalid interval count '{digits}'"))?;
    if count == 0 {
        return Err("interval count must be at least 1".to_string());
    }
    let multiplier = match unit.to_ascii_lowercase().as_str() {
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        _ => {
            return Err(format!(
                "unsupported interval unit '{unit}': expected s, m, or h"
            ));
        }
    };
    let ms = count
        .checked_mul(multiplier)
        .filter(|&v| v <= MAX_INTERVAL_MS)
        .ok_or_else(|| "interval exceeds maximum supported duration".to_string())?;
    Ok(ms)
}

fn parse_cron(raw: &str) -> Result<CronSchedule, String> {
    let fields: Vec<&str> = raw.split_whitespace().collect();
    if fields.len() != 5 {
        return Err(format!(
            "cron expression must have 5 fields (min hour dom month dow), got {}",
            fields.len()
        ));
    }

    let (minutes, _) = parse_field(fields[0], 0, 59, false)?;
    let (hours, _) = parse_field(fields[1], 0, 23, false)?;
    let (dom, dom_wildcard) = parse_field(fields[2], 1, 31, false)?;
    let (months, _) = parse_field(fields[3], 1, 12, false)?;
    let (dow_raw, dow_wildcard) = parse_field(fields[4], 0, 7, true)?;

    let mut minutes_arr = [false; 60];
    minutes_arr.copy_from_slice(&minutes[..60]);
    let mut hours_arr = [false; 24];
    hours_arr.copy_from_slice(&hours[..24]);
    let mut dom_arr = [false; 32];
    dom_arr[1..32].copy_from_slice(&dom[1..32]);
    let mut months_arr = [false; 13];
    months_arr[1..13].copy_from_slice(&months[1..13]);
    let mut dow_arr = [false; 7];
    dow_arr.copy_from_slice(&dow_raw[..7]);

    let schedule = CronSchedule {
        minutes: minutes_arr,
        hours: hours_arr,
        dom: dom_arr,
        months: months_arr,
        dow: dow_arr,
        dom_wildcard,
        dow_wildcard,
    };
    if !schedule.has_valid_calendar_day() {
        return Err(format!(
            "cron expression '{raw}' never matches any calendar date"
        ));
    }
    Ok(schedule)
}

fn parse_field(
    raw: &str,
    min: usize,
    max: usize,
    map_seven_to_zero: bool,
) -> Result<(Vec<bool>, bool), String> {
    let wildcard = raw == "*";
    let mut table = vec![false; max + 1];
    for part in raw.split(',') {
        if part.is_empty() {
            return Err(format!("empty list entry in cron field '{raw}'"));
        }
        let (range_part, step) = match part.split_once('/') {
            Some((left, right)) => {
                let step: usize = right
                    .parse()
                    .map_err(|_| format!("invalid step '{right}' in '{raw}'"))?;
                if step == 0 {
                    return Err(format!("cron step cannot be 0 in '{raw}'"));
                }
                (left, step)
            }
            None => (part, 1),
        };

        let (start, end) = if range_part == "*" {
            (min, max)
        } else if let Some((lo, hi)) = range_part.split_once('-') {
            let a: usize = lo
                .parse()
                .map_err(|_| format!("invalid value '{lo}' in '{raw}'"))?;
            let b: usize = hi
                .parse()
                .map_err(|_| format!("invalid value '{hi}' in '{raw}'"))?;
            if a < min || b > max || a > b {
                return Err(format!("cron range {a}-{b} out of bounds {min}..={max}"));
            }
            (a, b)
        } else {
            let single: usize = range_part
                .parse()
                .map_err(|_| format!("invalid value '{range_part}' in '{raw}'"))?;
            if single < min || single > max {
                return Err(format!("cron value {single} out of bounds {min}..={max}"));
            }
            (single, single)
        };

        let mut cur = start;
        while cur <= end {
            let slot = if map_seven_to_zero && cur == 7 {
                0
            } else {
                cur
            };
            table[slot] = true;
            cur += step;
        }
    }
    Ok((table, wildcard))
}

impl CronSchedule {
    fn has_valid_calendar_day(&self) -> bool {
        let mut date = Date::constant(2024, 1, 1);
        for _ in 0..1461 {
            if self.matches_date(date) {
                return true;
            }
            let Ok(next) = date.tomorrow() else {
                break;
            };
            date = next;
        }
        false
    }

    fn matches_date(&self, date: Date) -> bool {
        let month = date.month() as usize;
        if !self.months[month] {
            return false;
        }
        let day = date.day() as usize;
        let dom_match = self.dom[day];
        let dow_idx = weekday_index(date.weekday());
        let dow_match = self.dow[dow_idx];
        match (self.dom_wildcard, self.dow_wildcard) {
            (true, true) => true,
            (false, true) => dom_match,
            (true, false) => dow_match,
            (false, false) => dom_match || dow_match,
        }
    }

    pub fn next_after(&self, now_ms: u64) -> Option<u64> {
        self.next_after_in_tz(now_ms, &TimeZone::UTC)
    }

    pub fn next_after_in_tz(&self, now_ms: u64, tz: &TimeZone) -> Option<u64> {
        let next_whole_min_ms = (now_ms / 60_000).checked_add(1)?.checked_mul(60_000)?;
        let start_i64 = i64::try_from(next_whole_min_ms).ok()?;
        let start_dt = Timestamp::from_millisecond(start_i64)
            .ok()?
            .to_zoned_datetime(tz.clone())
            .datetime();

        let mut date = start_dt.date();
        let start_hour = start_dt.hour().max(0) as usize;
        let start_minute = start_dt.minute().max(0) as usize;

        for day_offset in 0..=MAX_CRON_SEARCH_DAYS {
            if self.matches_date(date) {
                let first_h = if day_offset == 0 { start_hour } else { 0 };
                for hour in first_h..24 {
                    if !self.hours[hour] {
                        continue;
                    }
                    let first_m = if day_offset == 0 && hour == start_hour {
                        start_minute
                    } else {
                        0
                    };
                    for (minute, allowed) in self.minutes.iter().enumerate().skip(first_m) {
                        if !*allowed {
                            continue;
                        }
                        let dt = DateTime::new(
                            date.year(),
                            date.month(),
                            date.day(),
                            hour as i8,
                            minute as i8,
                            0,
                            0,
                        )
                        .ok()?;
                        let ambiguous = tz.to_ambiguous_zoned_datetime(dt);
                        let earlier_ms = ambiguous
                            .clone()
                            .earlier()
                            .ok()
                            .and_then(|z| u64::try_from(z.timestamp().as_millisecond()).ok());
                        if let Some(ms_u64) = earlier_ms
                            && ms_u64 >= next_whole_min_ms
                        {
                            return Some(ms_u64);
                        }
                        let later_ms = ambiguous
                            .later()
                            .ok()
                            .and_then(|z| u64::try_from(z.timestamp().as_millisecond()).ok());
                        if let Some(ms_u64) = later_ms
                            && ms_u64 >= next_whole_min_ms
                        {
                            return Some(ms_u64);
                        }
                    }
                }
            }
            date = date.tomorrow().ok()?;
        }
        None
    }
}

fn weekday_index(weekday: Weekday) -> usize {
    match weekday {
        Weekday::Sunday => 0,
        Weekday::Monday => 1,
        Weekday::Tuesday => 2,
        Weekday::Wednesday => 3,
        Weekday::Thursday => 4,
        Weekday::Friday => 5,
        Weekday::Saturday => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc_ms(year: i16, month: i8, day: i8, hour: i8, minute: i8) -> u64 {
        DateTime::new(year, month, day, hour, minute, 0, 0)
            .unwrap()
            .to_zoned_datetime(TimeZone::UTC)
            .unwrap()
            .timestamp()
            .as_millisecond() as u64
    }

    #[test]
    fn parses_intervals_and_advances_linearly() {
        assert_eq!(
            ScheduleSpec::parse("every 30s").unwrap(),
            ScheduleSpec::IntervalMs(30_000)
        );
        assert_eq!(
            ScheduleSpec::parse("EVERY 1m").unwrap(),
            ScheduleSpec::IntervalMs(60_000)
        );
        let two_hours = ScheduleSpec::parse("every 2h").unwrap();
        assert_eq!(two_hours, ScheduleSpec::IntervalMs(7_200_000));
        assert_eq!(two_hours.next_after(1_000), Some(7_201_000));

        assert!(ScheduleSpec::parse("").is_err());
        assert!(ScheduleSpec::parse("every 0m").is_err());
        assert!(ScheduleSpec::parse("every 5d").is_err());
        assert!(ScheduleSpec::parse("every abc").is_err());
    }

    #[test]
    fn parses_cron_table_and_computes_next_fire() {
        let every_5m = ScheduleSpec::parse("*/5 * * * *").unwrap();
        let t = utc_ms(2026, 3, 2, 10, 2);
        assert_eq!(every_5m.next_after(t), Some(utc_ms(2026, 3, 2, 10, 5)));
        let exact = utc_ms(2026, 3, 2, 10, 5);
        assert_eq!(every_5m.next_after(exact), Some(utc_ms(2026, 3, 2, 10, 10)));

        let weekdays_9am = ScheduleSpec::parse("0 9 * * 1-5").unwrap();
        let fri_evening = utc_ms(2026, 3, 6, 18, 0);
        assert_eq!(
            weekdays_9am.next_after(fri_evening),
            Some(utc_ms(2026, 3, 9, 9, 0))
        );

        let sunday = ScheduleSpec::parse("15 8 * * 7").unwrap();
        let sat = utc_ms(2026, 3, 7, 12, 0);
        assert_eq!(sunday.next_after(sat), Some(utc_ms(2026, 3, 8, 8, 15)));

        let leap_day = ScheduleSpec::parse("0 0 29 2 *").unwrap();
        assert_eq!(
            leap_day.next_after(utc_ms(2026, 3, 1, 0, 0)),
            Some(utc_ms(2028, 2, 29, 0, 0))
        );

        assert!(ScheduleSpec::parse("* * * *").is_err());
        assert!(ScheduleSpec::parse("60 * * * *").is_err());
        assert!(ScheduleSpec::parse("*/0 * * * *").is_err());
        assert!(ScheduleSpec::parse("0 0 31 2 *").is_err());
    }

    #[test]
    fn computes_next_fire_in_iana_timezones_and_dst() {
        assert!(parse_timezone("Asia/Ho_Chi_Minh").is_ok());
        assert!(parse_timezone("Mars/Olympus").is_err());

        // 09:00 Asia/Ho_Chi_Minh (UTC+7) == 02:00 UTC
        let nine_am = ScheduleSpec::parse("0 9 * * *").unwrap();
        let t = utc_ms(2026, 3, 2, 1, 0);
        assert_eq!(
            nine_am.next_after_in_tz(t, Some("Asia/Ho_Chi_Minh")),
            Some(utc_ms(2026, 3, 2, 2, 0))
        );

        // US Spring-forward DST 2026-03-08 02:00 America/New_York does not exist; compatible() resolves deterministically.
        let two_thirty_ny = ScheduleSpec::parse("30 2 * * *").unwrap();
        let before_dst = utc_ms(2026, 3, 8, 6, 0); // 01:00 EST
        assert!(
            two_thirty_ny
                .next_after_in_tz(before_dst, Some("America/New_York"))
                .is_some()
        );
    }
}
