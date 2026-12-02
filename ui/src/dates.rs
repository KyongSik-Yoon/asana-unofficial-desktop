//! Asana 식 마감일·기간·시각 표기와 색 구분.

use crate::i18n::{Lang, S};
use chrono::{Datelike, Local, NaiveDate, NaiveTime, TimeZone};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DueTone {
    Overdue,
    Soon, // 오늘·내일
    Normal,
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn parse(d: &str) -> Option<NaiveDate> {
    if d.len() > 10 && d.contains('T')
        && let Ok(dt) = chrono::DateTime::parse_from_rfc3339(d)
    {
        return Some(dt.with_timezone(&Local).date_naive());
    }
    NaiveDate::parse_from_str(d.get(..10)?, "%Y-%m-%d").ok()
}

/// RFC3339 due_at 에서 로컬 시각 문자열("2:30pm" / "오후 2:30") 추출
pub fn format_time(due_at: &str, lang: Lang) -> Option<String> {
    let dt = chrono::DateTime::parse_from_rfc3339(due_at).ok()?.with_timezone(&Local);
    let clock = if lang == Lang::Ko {
        dt.format("%p %-I:%M").to_string().replace("AM", "오전").replace("PM", "오후")
    } else {
        dt.format("%-I:%M%P").to_string()
    };
    Some(clock)
}

/// RFC3339 due_at 에서 24시간 "HH:MM" 추출(피커 입력칸 초기값용)
pub fn time_hhmm(due_at: &str) -> Option<String> {
    let dt = chrono::DateTime::parse_from_rfc3339(due_at).ok()?.with_timezone(&Local);
    Some(dt.format("%H:%M").to_string())
}

/// 로컬 날짜 + "HH:MM" → RFC3339 UTC 문자열
pub fn combine_due_at(date: NaiveDate, hhmm: &str) -> Option<String> {
    let t = NaiveTime::parse_from_str(hhmm.trim(), "%H:%M").ok()?;
    let ndt = date.and_time(t);
    let local = Local.from_local_datetime(&ndt).earliest()?;
    Some(local.to_utc().to_rfc3339())
}

pub fn due_label(due: &str, s: &S, lang: Lang, now: NaiveDate) -> (String, DueTone) {
    let Some(d) = parse(due) else {
        return (due.to_string(), DueTone::Normal);
    };
    let diff = (d - now).num_days();
    let tone = if diff < 0 {
        DueTone::Overdue
    } else if diff <= 1 {
        DueTone::Soon
    } else {
        DueTone::Normal
    };
    let mut label = match diff {
        0 => s.today.to_string(),
        1 => s.tomorrow.to_string(),
        -1 => s.yesterday.to_string(),
        2..=6 => s.weekdays[d.weekday().num_days_from_monday() as usize].to_string(),
        _ => absolute(d, lang, now),
    };
    if due.len() > 10 && due.contains('T')
        && let Some(clock) = format_time(due, lang)
    {
        label.push(' ');
        label.push_str(&clock);
    }
    (label, tone)
}

/// 시작일~마감일(시각 포함) 범위 라벨
pub fn range_label(start_on: Option<&str>, due_on: Option<&str>, due_at: Option<&str>, s: &S, lang: Lang, now: NaiveDate) -> Option<(String, DueTone)> {
    let due_raw = due_at.or(due_on);
    match (start_on.and_then(parse), due_raw) {
        (Some(st), Some(d_raw)) => {
            let (end_lbl, tone) = due_label(d_raw, s, lang, now);
            let st_lbl = absolute(st, lang, now);
            Some((format!("{st_lbl} – {end_lbl}"), tone))
        }
        (None, Some(d_raw)) => Some(due_label(d_raw, s, lang, now)),
        (Some(st), None) => Some((format!("{} –", absolute(st, lang, now)), DueTone::Normal)),
        (None, None) => None,
    }
}

pub fn absolute(d: NaiveDate, lang: Lang, now: NaiveDate) -> String {
    const MON: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    match (lang, d.year() == now.year()) {
        (Lang::Ko, true) => format!("{}월 {}일", d.month(), d.day()),
        (Lang::Ko, false) => format!("{}년 {}월 {}일", d.year(), d.month(), d.day()),
        (Lang::En, true) => format!("{} {}", MON[d.month0() as usize], d.day()),
        (Lang::En, false) => format!("{} {}, {}", MON[d.month0() as usize], d.day(), d.year()),
    }
}

/// 활동 피드의 상대 시각("3분 전", "3 hours ago" 반올림, "어제", "11월 20일").
pub fn relative_time(ts: &str, lang: Lang) -> String {
    let Ok(t) = chrono::DateTime::parse_from_rfc3339(ts) else {
        return String::new();
    };
    let t = t.with_timezone(&Local);
    let now = Local::now();
    let mins = (now - t).num_minutes();
    let ko = lang == Lang::Ko;
    if mins < 1 {
        return if ko { "방금".into() } else { "Just now".into() };
    }
    if mins < 60 {
        return if ko { format!("{mins}분 전") } else if mins == 1 { "1 minute ago".into() } else { format!("{mins} minutes ago") };
    }
    let clock = if ko {
        t.format("%p %-I:%M").to_string().replace("AM", "오전").replace("PM", "오후")
    } else {
        t.format("%-I:%M%P").to_string()
    };
    // 웹 실측(2026-12-02 수신함): 오늘 1~5시간 전 → "N hours ago", 6시간 이상 오늘 → "Today at 10:14am",
    // 어제 → "Yesterday at …", 2~29일 전 → "N days ago", 30일 이상 → "Oct 30"
    if t.date_naive() == now.date_naive() {
        let hours = (now - t).num_hours();
        if (1..6).contains(&hours) {
            return if ko {
                format!("{hours}시간 전")
            } else if hours == 1 {
                "1 hour ago".into()
            } else {
                format!("{hours} hours ago")
            };
        }
        return if ko { format!("오늘 {clock}") } else { format!("Today at {clock}") };
    }
    let days = (now.date_naive() - t.date_naive()).num_days();
    if days == 1 {
        return if ko { format!("어제 {clock}") } else { format!("Yesterday at {clock}") };
    }
    if (2..30).contains(&days) {
        return if ko { format!("{days}일 전") } else { format!("{days} days ago") };
    }
    absolute(t.date_naive(), lang, now.date_naive())
}

/// 댓글 시각 호버용 절대 시각("Nov 27, 2026 at 5:18pm" / "2026년 11월 27일 오후 5:18").
pub fn absolute_time(ts: &str, lang: Lang) -> String {
    let Ok(t) = chrono::DateTime::parse_from_rfc3339(ts) else {
        return String::new();
    };
    let t = t.with_timezone(&Local);
    let d = t.date_naive();
    match lang {
        Lang::Ko => {
            let clock = t.format("%p %-I:%M").to_string().replace("AM", "오전").replace("PM", "오후");
            format!("{}년 {}월 {}일 {clock}", d.year(), d.month(), d.day())
        }
        Lang::En => {
            const MON: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
            let clock = t.format("%-I:%M%P").to_string();
            format!("{} {}, {} at {clock}", MON[d.month0() as usize], d.day(), d.year())
        }
    }
}

/// 수신함 날짜 묶음 머리글(웹 실측: Today / Yesterday / Past 7 Days(2~7일) / Earlier(8일+))
pub fn day_group(ts: &str, lang: Lang) -> String {
    let Ok(t) = chrono::DateTime::parse_from_rfc3339(ts) else { return String::new() };
    let d = t.with_timezone(&Local).date_naive();
    let today = today();
    let ko = lang == Lang::Ko;
    match (today - d).num_days() {
        0 => (if ko { "오늘" } else { "Today" }).into(),
        1 => (if ko { "어제" } else { "Yesterday" }).into(),
        2..=7 => (if ko { "지난 7일" } else { "Past 7 Days" }).into(),
        _ => (if ko { "이전" } else { "Earlier" }).into(),
    }
}

/// 홈 화면 상단 날짜("11월 23일 일요일").
pub fn home_date(lang: Lang, s: &S) -> String {
    let d = today();
    let wd = s.weekdays[d.weekday().num_days_from_monday() as usize];
    match lang {
        Lang::Ko => format!("{}월 {}일 {}", d.month(), d.day(), wd),
        Lang::En => {
            let full = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
            format!("{}, {} {}", wd, full[d.month0() as usize], d.day())
        }
    }
}

/// 홈 상단 완료 수 집계 시작일: 0("My week")은 월요일 시작 달력 주, 1("My month")은 1일 시작 달력 월(추정).
pub fn home_period_start(today: NaiveDate, period: u8) -> NaiveDate {
    if period == 1 {
        today.with_day(1).unwrap_or(today)
    } else {
        today - chrono::Duration::days(today.weekday().num_days_from_monday() as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::KO;

    #[test]
    fn relative_time_matches_web() {
        let at = |d: chrono::Duration| (Local::now() - d).to_rfc3339();
        let now = Local::now();
        // 오늘 1~5시간 전 → "N hours ago", 6시간 이상 오늘 → "Today at …"
        if chrono::Timelike::hour(&now) >= 3 {
            assert_eq!(relative_time(&at(chrono::Duration::hours(2)), Lang::En), "2 hours ago");
        }
        if chrono::Timelike::hour(&now) >= 7 {
            assert!(relative_time(&at(chrono::Duration::hours(6)), Lang::En).starts_with("Today at "));
        }
        assert_eq!(relative_time(&at(chrono::Duration::minutes(5)), Lang::En), "5 minutes ago");
        assert_eq!(relative_time(&at(chrono::Duration::days(21)), Lang::En), "21 days ago");
        assert_eq!(relative_time(&at(chrono::Duration::days(27)), Lang::En), "27 days ago");
        let old = relative_time(&at(chrono::Duration::days(31)), Lang::En);
        assert!(!old.contains("ago"), "{old}");
        assert_eq!(day_group(&at(chrono::Duration::days(7)), Lang::En), "Past 7 Days");
        assert_eq!(day_group(&at(chrono::Duration::days(8)), Lang::En), "Earlier");
    }

    #[test]
    fn labels() {
        let now = NaiveDate::from_ymd_opt(2026, 11, 23).unwrap(); // 월요일
        assert_eq!(due_label("2026-11-23", &KO, Lang::Ko, now), ("오늘".into(), DueTone::Soon));
        assert_eq!(due_label("2026-11-24", &KO, Lang::Ko, now), ("내일".into(), DueTone::Soon));
        assert_eq!(due_label("2026-11-22", &KO, Lang::Ko, now), ("어제".into(), DueTone::Overdue));
        assert_eq!(due_label("2026-11-26", &KO, Lang::Ko, now).0, "목요일");
        assert_eq!(due_label("2026-12-25", &KO, Lang::Ko, now).0, "12월 25일");
        assert_eq!(due_label("2027-01-03", &KO, Lang::Ko, now).0, "2027년 1월 3일");
        let r = range_label(Some("2026-11-20"), Some("2026-11-24"), None, &KO, Lang::Ko, now).unwrap();
        assert_eq!(r, ("11월 20일 – 내일".into(), DueTone::Soon));
    }

    #[test]
    fn home_period_calendar_bounds() {
        let mon = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(); // 월요일
        assert_eq!(home_period_start(mon, 0), mon);
        assert_eq!(home_period_start(mon, 1), NaiveDate::from_ymd_opt(2026, 11, 1).unwrap());

        let wed = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(); // 수요일
        assert_eq!(home_period_start(wed, 0), mon);
        assert_eq!(home_period_start(wed, 1), NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());

        let sun = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap(); // 일요일
        assert_eq!(home_period_start(sun, 0), mon);
    }
}
