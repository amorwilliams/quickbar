//! Lightweight schedule helpers: once / every / 5-field cron → nextRunAt.
//!
//! Timezone handling uses a fixed offset table for common IANA zones used in
//! Quickbar prefs (Asia/Shanghai = UTC+8). Unknown zones fall back to local
//! offset via libc when available, else UTC.

use super::model::{
    now_ms, AutomationTrigger, MissedRunPolicy, ScheduleKind, TriggerType,
};

/// Approximate timezone offset in minutes east of UTC.
pub fn timezone_offset_minutes(tz: &str) -> i32 {
    match tz.trim() {
        "UTC" | "Etc/UTC" | "Z" => 0,
        "Asia/Shanghai" | "Asia/Hong_Kong" | "Asia/Taipei" | "Asia/Singapore" => 8 * 60,
        "Asia/Tokyo" | "Asia/Seoul" => 9 * 60,
        "America/Los_Angeles" | "US/Pacific" => -8 * 60,
        "America/New_York" | "US/Eastern" => -5 * 60,
        "Europe/London" => 0,
        "Europe/Berlin" | "Europe/Paris" => 60,
        _ => local_offset_minutes(),
    }
}

fn local_offset_minutes() -> i32 {
    // Best-effort: compare local vs UTC for "now".
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let utc = time_parts_utc(now as u64);
    // Use chrono-less localtime via libc
    #[cfg(unix)]
    {
        unsafe {
            let mut t = now;
            let tm = libc::localtime(&mut t);
            if tm.is_null() {
                return 0;
            }
            let local_hour = (*tm).tm_hour;
            let local_min = (*tm).tm_min;
            let mut diff = (local_hour * 60 + local_min) - (utc.hour as i32 * 60 + utc.minute as i32);
            // wrap around day boundary
            if diff > 12 * 60 {
                diff -= 24 * 60;
            } else if diff < -12 * 60 {
                diff += 24 * 60;
            }
            return diff;
        }
    }
    #[cfg(not(unix))]
    {
        let _ = utc;
        0
    }
}

#[derive(Debug, Clone, Copy)]
struct Civil {
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    weekday: u32, // 0=Sun .. 6=Sat
}

fn time_parts_utc(unix_secs: u64) -> Civil {
    // Civil from unix via days since 1970-01-01 (Thursday).
    let days = (unix_secs / 86400) as i64;
    let rem = (unix_secs % 86400) as u32;
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    let weekday = ((days + 4).rem_euclid(7)) as u32;

    // Algorithm from civil_from_days (Howard Hinnant)
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };

    Civil {
        year: y as i32,
        month: m as u32,
        day: d as u32,
        hour,
        minute,
        second,
        weekday,
    }
}

fn civil_to_unix_utc(c: Civil) -> u64 {
    let y = if c.month <= 2 {
        c.year - 1
    } else {
        c.year
    } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if c.month > 2 {
        c.month - 3
    } else {
        c.month + 9
    } as u64;
    let doy = (153 * mp + 2) / 5 + c.day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = (era * 146097 + doe as i64 - 719468) as i64;
    let secs = days * 86400
        + c.hour as i64 * 3600
        + c.minute as i64 * 60
        + c.second as i64;
    secs.max(0) as u64
}

fn local_civil(unix_ms: u64, offset_min: i32) -> Civil {
    let adjusted = (unix_ms as i64 / 1000) + (offset_min as i64 * 60);
    time_parts_utc(adjusted.max(0) as u64)
}

fn local_civil_to_unix_ms(c: Civil, offset_min: i32) -> u64 {
    let utc_secs = civil_to_unix_utc(c) as i64 - (offset_min as i64 * 60);
    (utc_secs.max(0) as u64) * 1000
}

#[derive(Debug, Clone)]
struct CronField {
    /// Sorted unique values, or empty meaning "*" (all).
    values: Vec<u32>,
    min: u32,
    max: u32,
}

impl CronField {
    fn parse(raw: &str, min: u32, max: u32) -> Result<Self, String> {
        let raw = raw.trim();
        if raw == "*" {
            return Ok(Self {
                values: vec![],
                min,
                max,
            });
        }
        let mut values = Vec::new();
        for part in raw.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if let Some((range, step_s)) = part.split_once('/') {
                let step: u32 = step_s
                    .parse()
                    .map_err(|_| format!("bad cron step: {part}"))?;
                if step == 0 {
                    return Err("cron step cannot be 0".into());
                }
                let (lo, hi) = if range == "*" {
                    (min, max)
                } else if let Some((a, b)) = range.split_once('-') {
                    (
                        a.parse().map_err(|_| format!("bad cron range: {part}"))?,
                        b.parse().map_err(|_| format!("bad cron range: {part}"))?,
                    )
                } else {
                    let v: u32 = range.parse().map_err(|_| format!("bad cron: {part}"))?;
                    (v, max)
                };
                let mut v = lo;
                while v <= hi {
                    if v >= min && v <= max {
                        values.push(v);
                    }
                    v += step;
                }
            } else if let Some((a, b)) = part.split_once('-') {
                let lo: u32 = a.parse().map_err(|_| format!("bad cron range: {part}"))?;
                let hi: u32 = b.parse().map_err(|_| format!("bad cron range: {part}"))?;
                for v in lo..=hi {
                    if v >= min && v <= max {
                        values.push(v);
                    }
                }
            } else {
                let v: u32 = part.parse().map_err(|_| format!("bad cron value: {part}"))?;
                if v < min || v > max {
                    return Err(format!("cron value {v} out of range {min}-{max}"));
                }
                values.push(v);
            }
        }
        values.sort_unstable();
        values.dedup();
        if values.is_empty() {
            return Err(format!("empty cron field: {raw}"));
        }
        Ok(Self { values, min, max })
    }

    fn matches(&self, v: u32) -> bool {
        if self.values.is_empty() {
            v >= self.min && v <= self.max
        } else {
            self.values.contains(&v)
        }
    }

    fn next_after(&self, v: u32) -> Option<u32> {
        if self.values.is_empty() {
            if v < self.max {
                Some(v + 1)
            } else {
                None
            }
        } else {
            self.values.iter().copied().find(|&x| x > v)
        }
    }

    fn first(&self) -> u32 {
        if self.values.is_empty() {
            self.min
        } else {
            self.values[0]
        }
    }
}

#[derive(Debug, Clone)]
pub struct CronExpr {
    minute: CronField,
    hour: CronField,
    day: CronField,
    month: CronField,
    /// 0=Sun .. 6=Sat (also accept 7 as Sun)
    weekday: CronField,
}

impl CronExpr {
    pub fn parse(expr: &str) -> Result<Self, String> {
        let parts: Vec<_> = expr.split_whitespace().collect();
        if parts.len() != 5 {
            return Err(format!(
                "cron must have 5 fields (min hour dom mon dow), got {}",
                parts.len()
            ));
        }
        Ok(Self {
            minute: CronField::parse(parts[0], 0, 59)?,
            hour: CronField::parse(parts[1], 0, 23)?,
            day: CronField::parse(parts[2], 1, 31)?,
            month: CronField::parse(parts[3], 1, 12)?,
            weekday: CronField::parse(parts[4], 0, 7)?,
        })
    }

    fn weekday_ok(&self, wd: u32) -> bool {
        if self.weekday.values.is_empty() {
            return true;
        }
        self.weekday.values.iter().any(|&v| v == wd || (v == 7 && wd == 0))
    }

    /// Next fire strictly after `after_ms` in the given timezone.
    pub fn next_after(&self, after_ms: u64, offset_min: i32) -> Option<u64> {
        let start = after_ms + 60_000; // next minute boundary
        let mut civil = local_civil(start, offset_min);
        civil.second = 0;
        // Advance minute to candidate
        for _day_guard in 0..(366 * 5) {
            // month
            if !self.month.matches(civil.month) {
                match self.month.next_after(civil.month) {
                    Some(m) => {
                        civil.month = m;
                        civil.day = 1;
                        civil.hour = 0;
                        civil.minute = 0;
                    }
                    None => {
                        civil.year += 1;
                        civil.month = self.month.first();
                        civil.day = 1;
                        civil.hour = 0;
                        civil.minute = 0;
                    }
                }
                continue;
            }
            let dim = days_in_month(civil.year, civil.month);
            if civil.day > dim {
                civil.month += 1;
                civil.day = 1;
                civil.hour = 0;
                civil.minute = 0;
                if civil.month > 12 {
                    civil.month = 1;
                    civil.year += 1;
                }
                continue;
            }
            let wd = weekday_of(civil.year, civil.month, civil.day);
            let day_ok = self.day.matches(civil.day);
            let wd_ok = self.weekday_ok(wd);
            // Standard cron: if both day and weekday are restricted, either may match.
            let day_restricted = !self.day.values.is_empty();
            let wd_restricted = !self.weekday.values.is_empty();
            let date_ok = if day_restricted && wd_restricted {
                day_ok || wd_ok
            } else {
                day_ok && wd_ok
            };
            if !date_ok {
                civil.day += 1;
                civil.hour = 0;
                civil.minute = 0;
                continue;
            }
            if !self.hour.matches(civil.hour) {
                match self.hour.next_after(civil.hour) {
                    Some(h) => {
                        civil.hour = h;
                        civil.minute = 0;
                    }
                    None => {
                        civil.day += 1;
                        civil.hour = 0;
                        civil.minute = 0;
                    }
                }
                continue;
            }
            if !self.minute.matches(civil.minute) {
                match self.minute.next_after(civil.minute) {
                    Some(m) => civil.minute = m,
                    None => {
                        civil.hour += 1;
                        civil.minute = 0;
                        if civil.hour > 23 {
                            civil.hour = 0;
                            civil.day += 1;
                        }
                    }
                }
                continue;
            }
            let ms = local_civil_to_unix_ms(civil, offset_min);
            if ms > after_ms {
                return Some(ms);
            }
            // bump one minute
            civil.minute += 1;
            if civil.minute > 59 {
                civil.minute = 0;
                civil.hour += 1;
                if civil.hour > 23 {
                    civil.hour = 0;
                    civil.day += 1;
                }
            }
        }
        None
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn weekday_of(year: i32, month: u32, day: u32) -> u32 {
    let c = Civil {
        year,
        month,
        day,
        hour: 12,
        minute: 0,
        second: 0,
        weekday: 0,
    };
    time_parts_utc(civil_to_unix_utc(c)).weekday
}

/// Refresh derived `dtstart` / `nextRunAt` on a schedule trigger.
pub fn refresh_trigger(trigger: &mut AutomationTrigger, now: Option<u64>) {
    if trigger.trigger_type != TriggerType::Schedule {
        trigger.next_run_at = None;
        return;
    }
    let now = now.unwrap_or_else(now_ms);
    if trigger.dtstart.is_none() {
        trigger.dtstart = Some(now);
    }
    let offset = timezone_offset_minutes(&trigger.timezone);
    let kind = trigger.kind.clone().unwrap_or_else(|| {
        if trigger.every_minutes.is_some() {
            ScheduleKind::Every
        } else if trigger.at.is_some() {
            ScheduleKind::Once
        } else if trigger
            .rrule
            .as_deref()
            .map(|s| s.contains('='))
            .unwrap_or(false)
        {
            ScheduleKind::Rrule
        } else {
            ScheduleKind::Cron
        }
    });
    trigger.kind = Some(kind.clone());

    let next = match kind {
        ScheduleKind::Once => {
            let at = trigger.at.or(trigger.next_run_at).unwrap_or(now);
            trigger.at = Some(at);
            if at > now {
                Some(at)
            } else {
                None
            }
        }
        ScheduleKind::Every => {
            let mins = trigger.every_minutes.unwrap_or(60).max(1);
            let interval = mins.saturating_mul(60_000);
            let base = trigger.dtstart.unwrap_or(now);
            if now < base {
                Some(base)
            } else {
                let elapsed = now.saturating_sub(base);
                let steps = elapsed / interval + 1;
                Some(base + steps * interval)
            }
        }
        ScheduleKind::Cron => {
            let expr = trigger.rrule.as_deref().unwrap_or("0 9 * * 1-5");
            match CronExpr::parse(expr) {
                Ok(cron) => cron.next_after(now, offset),
                Err(_) => None,
            }
        }
        ScheduleKind::Rrule => {
            // Minimal RRULE: FREQ=DAILY/WEEKLY/HOURLY with INTERVAL; BYHOUR/BYMINUTE optional.
            parse_simple_rrule(trigger.rrule.as_deref().unwrap_or(""), now, offset)
        }
    };
    trigger.next_run_at = next;
}

fn parse_simple_rrule(raw: &str, after_ms: u64, offset_min: i32) -> Option<u64> {
    let upper = raw.to_ascii_uppercase();
    if upper.contains("FREQ=HOURLY") {
        let interval = extract_rrule_int(&upper, "INTERVAL").unwrap_or(1).max(1);
        let base = after_ms - (after_ms % 3_600_000) + 3_600_000 * interval;
        return Some(base.max(after_ms + 60_000));
    }
    if upper.contains("FREQ=DAILY") {
        let interval = extract_rrule_int(&upper, "INTERVAL").unwrap_or(1).max(1);
        let hour = extract_rrule_int(&upper, "BYHOUR").unwrap_or(9) as u32;
        let minute = extract_rrule_int(&upper, "BYMINUTE").unwrap_or(0) as u32;
        let mut civil = local_civil(after_ms + 60_000, offset_min);
        civil.hour = hour;
        civil.minute = minute;
        civil.second = 0;
        let mut ms = local_civil_to_unix_ms(civil, offset_min);
        while ms <= after_ms {
            civil.day += 1;
            let dim = days_in_month(civil.year, civil.month);
            if civil.day > dim {
                civil.day = 1;
                civil.month += 1;
                if civil.month > 12 {
                    civil.month = 1;
                    civil.year += 1;
                }
            }
            // skip by interval days from first candidate — approximate: add interval days
            if interval > 1 {
                civil.day = civil.day.saturating_add((interval as u32).saturating_sub(1));
                while civil.day > days_in_month(civil.year, civil.month) {
                    civil.day -= days_in_month(civil.year, civil.month);
                    civil.month += 1;
                    if civil.month > 12 {
                        civil.month = 1;
                        civil.year += 1;
                    }
                }
            }
            ms = local_civil_to_unix_ms(civil, offset_min);
        }
        return Some(ms);
    }
    // WEEKLY → treat as cron Mon-Fri 09:00 fallback if BYDAY missing
    if upper.contains("FREQ=WEEKLY") {
        let expr = CronExpr::parse("0 9 * * 1-5").ok()?;
        return expr.next_after(after_ms, offset_min);
    }
    None
}

fn extract_rrule_int(upper: &str, key: &str) -> Option<u64> {
    let needle = format!("{key}=");
    let idx = upper.find(&needle)?;
    let rest = &upper[idx + needle.len()..];
    let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    num.parse().ok()
}

/// Human-readable schedule summary + next N fire times.
pub fn describe_schedule(trigger: &AutomationTrigger, count: usize) -> (String, Vec<u64>) {
    let mut t = trigger.clone();
    refresh_trigger(&mut t, None);
    let offset = timezone_offset_minutes(&t.timezone);
    let summary = match t.kind.as_ref() {
        Some(ScheduleKind::Once) => {
            let at = t.at.or(t.next_run_at);
            let when = at
                .map(|ms| format_ms_tz(ms, offset))
                .unwrap_or_else(|| "未设置".into());
            let relative = at
                .map(|ms| {
                    let now = now_ms();
                    if ms > now {
                        let secs = (ms - now) / 1000;
                        if secs < 90 {
                            format!("（{} 秒后）", secs.max(1))
                        } else if secs < 3600 {
                            format!("（{} 分钟后）", (secs + 30) / 60)
                        } else {
                            format!("（{} 小时后）", (secs + 1800) / 3600)
                        }
                    } else {
                        String::new()
                    }
                })
                .unwrap_or_default();
            format!("一次性 · {when}{relative}")
        }
        Some(ScheduleKind::Every) => format!("每 {} 分钟", t.every_minutes.unwrap_or(60)),
        Some(ScheduleKind::Cron) => format!("Cron · {}", t.rrule.clone().unwrap_or_default()),
        Some(ScheduleKind::Rrule) => format!("RRULE · {}", t.rrule.clone().unwrap_or_default()),
        None => "手动".into(),
    };
    let mut times = Vec::new();
    // Once schedules only ever have a single next fire — don't invent cron previews.
    let max = if matches!(t.kind, Some(ScheduleKind::Once)) {
        count.min(1)
    } else {
        count
    };
    let mut cursor = now_ms();
    for _ in 0..max {
        let mut probe = t.clone();
        refresh_trigger(&mut probe, Some(cursor));
        if let Some(n) = probe.next_run_at {
            times.push(n);
            cursor = n;
        } else {
            break;
        }
    }
    (summary, times)
}

fn format_ms_tz(ms: u64, offset_min: i32) -> String {
    let c = local_civil(ms, offset_min);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        c.year, c.month, c.day, c.hour, c.minute
    )
}

/// Decide whether a missed run should fire now.
pub fn should_catch_up(
    next_run_at: Option<u64>,
    now: u64,
    policy: &MissedRunPolicy,
    grace_minutes: u64,
) -> bool {
    let Some(due) = next_run_at else {
        return false;
    };
    if due > now {
        return false;
    }
    match policy {
        MissedRunPolicy::Skip => false,
        MissedRunPolicy::RunOnce | MissedRunPolicy::RunAll => true,
        MissedRunPolicy::RunOnceWithinGrace => {
            let grace_ms = grace_minutes.saturating_mul(60_000);
            now.saturating_sub(due) <= grace_ms
        }
    }
}

/// Persisted due instant for scheduler catch-up / fire checks.
///
/// Important: `refresh_trigger` clears `next_run_at` for past-due `once`
/// schedules. The scheduler must read this *before* refresh so a due `at`
/// is not silently dropped between ticks.
pub fn schedule_due_at(trigger: &AutomationTrigger) -> Option<u64> {
    let kind = trigger.kind.clone().unwrap_or_else(|| {
        if trigger.every_minutes.is_some() {
            ScheduleKind::Every
        } else if trigger.at.is_some() {
            ScheduleKind::Once
        } else if trigger
            .rrule
            .as_deref()
            .map(|s| s.contains('='))
            .unwrap_or(false)
        {
            ScheduleKind::Rrule
        } else {
            ScheduleKind::Cron
        }
    });
    match kind {
        ScheduleKind::Once => trigger.at.or(trigger.next_run_at),
        _ => trigger.next_run_at.or(trigger.at),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cron_weekday_morning() {
        let cron = CronExpr::parse("0 9 * * 1-5").unwrap();
        // 2024-01-01 was Monday 00:00 UTC → with +8, local Monday.
        let after = 1_704_067_200_000u64; // 2024-01-01 00:00 UTC
        let next = cron.next_after(after, 8 * 60).expect("next");
        let civil = local_civil(next, 8 * 60);
        assert_eq!(civil.hour, 9);
        assert_eq!(civil.minute, 0);
        assert!((1..=5).contains(&civil.weekday) || civil.weekday == 0);
    }

    #[test]
    fn every_minutes() {
        let mut t = AutomationTrigger {
            trigger_type: TriggerType::Schedule,
            kind: Some(ScheduleKind::Every),
            every_minutes: Some(30),
            timezone: "UTC".into(),
            dtstart: Some(1_000_000),
            ..AutomationTrigger::default()
        };
        refresh_trigger(&mut t, Some(1_000_000 + 60_000));
        assert!(t.next_run_at.unwrap() > 1_000_000);
    }

    #[test]
    fn catch_up_grace() {
        let now = 10_000_000u64;
        assert!(should_catch_up(
            Some(now - 60_000),
            now,
            &MissedRunPolicy::RunOnceWithinGrace,
            10
        ));
        assert!(!should_catch_up(
            Some(now.saturating_sub(60_000 * 1_000)),
            now,
            &MissedRunPolicy::RunOnceWithinGrace,
            10
        ));
        assert!(!should_catch_up(
            Some(now - 1),
            now,
            &MissedRunPolicy::Skip,
            10
        ));
    }

    #[test]
    fn once_trigger_next_then_clears() {
        let now = now_ms();
        let at = now + 60_000;
        let mut t = AutomationTrigger {
            trigger_type: TriggerType::Schedule,
            kind: Some(ScheduleKind::Once),
            at: Some(at),
            timezone: "Asia/Shanghai".into(),
            ..AutomationTrigger::default()
        };
        refresh_trigger(&mut t, Some(now));
        assert_eq!(t.next_run_at, Some(at));
        assert_eq!(schedule_due_at(&t), Some(at));
        let (summary, next) = describe_schedule(&t, 3);
        assert!(summary.contains("一次性"), "summary={summary}");
        assert_eq!(next.len(), 1);
        // After the fire time, refresh clears next_run_at — but due_at keeps `at`.
        refresh_trigger(&mut t, Some(at + 1));
        assert_eq!(t.next_run_at, None);
        assert_eq!(schedule_due_at(&t), Some(at));
    }

    #[test]
    fn once_fires_exactly_once_at_instant() {
        let at = 1_800_000_000_000u64;
        let mut t = AutomationTrigger {
            trigger_type: TriggerType::Schedule,
            kind: Some(ScheduleKind::Once),
            at: Some(at),
            timezone: "UTC".into(),
            ..AutomationTrigger::default()
        };
        // Before: next is at.
        refresh_trigger(&mut t, Some(at - 5_000));
        assert_eq!(t.next_run_at, Some(at));
        // Exactly at: refresh clears next (display), due stays at for the tick.
        refresh_trigger(&mut t, Some(at));
        assert_eq!(t.next_run_at, None);
        assert_eq!(schedule_due_at(&t), Some(at));
        assert!(should_catch_up(
            schedule_due_at(&t),
            at,
            &MissedRunPolicy::RunOnceWithinGrace,
            720
        ));
    }

    #[test]
    fn missed_once_within_and_outside_grace() {
        let at = 1_800_000_000_000u64;
        let grace = 60u64; // minutes
        let within = at + 30 * 60_000;
        let outside = at + 90 * 60_000;
        assert!(should_catch_up(
            Some(at),
            within,
            &MissedRunPolicy::RunOnceWithinGrace,
            grace
        ));
        assert!(!should_catch_up(
            Some(at),
            outside,
            &MissedRunPolicy::RunOnceWithinGrace,
            grace
        ));
        assert!(should_catch_up(
            Some(at),
            outside,
            &MissedRunPolicy::RunOnce,
            grace
        ));
        assert!(!should_catch_up(
            Some(at),
            outside,
            &MissedRunPolicy::Skip,
            grace
        ));
    }
}
