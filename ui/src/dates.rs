//! Asana 식 마감일·기간·시각 표기와 색 구분.

use crate::i18n::{Lang, S};
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};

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

/// 마감 시각을 언제 붙이는가.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeShown {
    /// 웹 목록·보드 실측(2026-12-10, docs/PARITY.md §9): 마감이 오늘·내일일 때만
    TodayTomorrow,
    /// 아직 못 잰 곳(태스크 패널 등, 추정): 항상
    Always,
}

/// 마감일 글자. `start` 가 있으면 범위이고, 좁은 칸에서는 `start` / `– end` 두 줄로 접는다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueText {
    pub start: Option<String>,
    pub end: String,
    pub tone: DueTone,
}

impl DueText {
    pub fn one_line(&self) -> String {
        match &self.start {
            Some(st) => format!("{st} – {}", self.end),
            None => self.end.clone(),
        }
    }

    /// 두 줄로 접을 때의 둘째 줄. 웹처럼 줄표가 둘째 줄 앞에 온다
    /// (웹은 그 앞에 공백 한 칸이 더 있다 — 한국어 연도 범위가 기본 폭에 들어가도록 뺐다).
    pub fn second_line(&self) -> String {
        format!("– {}", self.end)
    }
}

pub fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

/// 한 날짜 라벨(시각은 항상 붙인다). 색은 날짜로만 정한다 — 못 잰 화면(홈 위젯 등)용.
pub fn due_label(due: &str, s: &S, lang: Lang, now: NaiveDate) -> (String, DueTone) {
    match due_parts(None, None, Some(due), s, lang, now.and_time(NaiveTime::MIN), TimeShown::Always) {
        Some(p) => (p.end, p.tone),
        None => (due.to_string(), DueTone::Normal),
    }
}

/// 시작일~마감일 라벨을 한 줄로(시각은 항상 붙인다 — 태스크 패널은 웹을 못 재서 추정).
pub fn range_label(start_on: Option<&str>, due_on: Option<&str>, due_at: Option<&str>, s: &S, lang: Lang, now: NaiveDateTime) -> Option<(String, DueTone)> {
    due_parts(start_on, due_on, due_at, s, lang, now, TimeShown::Always).map(|p| (p.one_line(), p.tone))
}

/// 웹 Asana 의 마감일 표기(실측 2026-12-10, docs/PARITY.md §9).
/// - 한 날짜: 오늘·내일·어제 낱말, +2~+6일은 요일, 그 밖은 날짜(올해가 아니면 연도).
/// - 범위: 오늘인 끝점만 낱말이고 나머지는 날짜. 한쪽이라도 올해가 아니면 양쪽에 연도. 올해·같은 달이면 끝은 날짜 숫자만.
/// - 색: 날짜가 지났거나, 시각이 있고 그 시각이 지났으면 지남. 오늘·내일은 임박.
pub fn due_parts(start_on: Option<&str>, due_on: Option<&str>, due_at: Option<&str>, s: &S, lang: Lang, now: NaiveDateTime, time: TimeShown) -> Option<DueText> {
    let today = now.date();
    let start = start_on.and_then(parse);
    let Some(raw) = due_at.or(due_on) else {
        // 시작일만 있는 작업(웹에서는 만들 수 없지만 API 로는 생긴다)
        return start.map(|st| DueText { start: None, end: format!("{} –", absolute(st, lang, today)), tone: DueTone::Normal });
    };
    let Some(d) = parse(raw) else {
        return Some(DueText { start: None, end: raw.to_string(), tone: DueTone::Normal });
    };
    let at = if raw.len() > 10 && raw.contains('T') {
        chrono::DateTime::parse_from_rfc3339(raw).ok().map(|dt| dt.with_timezone(&Local).naive_local())
    } else {
        None
    };
    let diff = (d - today).num_days();
    let tone = if diff < 0 || at.is_some_and(|t| t < now) {
        DueTone::Overdue
    } else if diff <= 1 {
        DueTone::Soon
    } else {
        DueTone::Normal
    };
    let clock = match time {
        TimeShown::TodayTomorrow if !(0..=1).contains(&diff) => None,
        _ => at.and_then(|_| format_time(raw, lang)),
    };
    let with_clock = |mut label: String| {
        if let Some(c) = &clock {
            label.push(' ');
            label.push_str(c);
        }
        label
    };
    let st = match start {
        Some(st) if st != d => st,
        _ => {
            let label = match diff {
                0 => s.today.to_string(),
                1 => s.tomorrow.to_string(),
                -1 => s.yesterday.to_string(),
                2..=6 => s.weekdays[d.weekday().num_days_from_monday() as usize].to_string(),
                _ => absolute(d, lang, today),
            };
            return Some(DueText { start: None, end: with_clock(label), tone });
        }
    };
    let years = st.year() != today.year() || d.year() != today.year();
    let point = |x: NaiveDate| if x == today { s.today.to_string() } else { month_day(x, lang, years) };
    let end = if d != today && st != today && !years && st.month() == d.month() {
        match lang {
            Lang::Ko => format!("{}일", d.day()),
            Lang::En => d.day().to_string(),
        }
    } else {
        point(d)
    };
    Some(DueText { start: Some(point(st)), end: with_clock(end), tone })
}

fn month_day(d: NaiveDate, lang: Lang, with_year: bool) -> String {
    const MON: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    match (lang, with_year) {
        (Lang::Ko, false) => format!("{}월 {}일", d.month(), d.day()),
        (Lang::Ko, true) => format!("{}년 {}월 {}일", d.year(), d.month(), d.day()),
        (Lang::En, false) => format!("{} {}", MON[d.month0() as usize], d.day()),
        (Lang::En, true) => format!("{} {}, {}", MON[d.month0() as usize], d.day(), d.year()),
    }
}

pub fn absolute(d: NaiveDate, lang: Lang, now: NaiveDate) -> String {
    month_day(d, lang, d.year() != now.year())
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
    use crate::i18n::{EN, KO};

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
        let r = range_label(Some("2026-11-20"), Some("2026-11-24"), None, &KO, Lang::Ko, now.and_time(NaiveTime::MIN)).unwrap();
        assert_eq!(r, ("11월 20일 – 24일".into(), DueTone::Soon));
    }

    /// 웹 실측표(2026-12-10 목 23:08, 내 작업 목록·보드 — docs/PARITY.md §9)를 그대로 옮긴 것.
    /// 시각이 붙은 마감은 로컬 시각으로 만든다(CI 는 UTC, 실측은 KST 라 `…Z` 를 박아 두면 날짜가 어긋난다).
    #[test]
    fn web_due_rules_measured_2026_12_10() {
        use DueTone::{Normal, Overdue, Soon};
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let now = day(2026, 12, 10).and_hms_opt(23, 8, 0).unwrap();
        let ymd = |d: NaiveDate| d.format("%Y-%m-%d").to_string();
        let at = |d: NaiveDate, hhmm: &str| combine_due_at(d, hhmm).unwrap();
        let today = now.date();
        // (시작, 마감 날짜, 마감 시각, 웹 글자, 색)
        type Row = (Option<NaiveDate>, NaiveDate, Option<&'static str>, &'static str, DueTone);
        let rows: &[Row] = &[
            (None, today, None, "Today", Soon),
            (None, day(2026, 12, 11), None, "Tomorrow", Soon),
            (None, day(2026, 12, 9), None, "Yesterday", Overdue),
            (None, day(2026, 12, 12), None, "Saturday", Normal),
            (None, day(2026, 12, 16), None, "Wednesday", Normal),
            (None, day(2026, 12, 17), None, "Dec 17", Normal),
            (None, day(2026, 12, 8), None, "Dec 8", Overdue),
            (None, day(2027, 1, 19), None, "Jan 19, 2027", Normal),
            (None, day(2025, 12, 24), None, "Dec 24, 2025", Overdue),
            (None, today, Some("17:00"), "Today 5:00pm", Overdue),
            (None, today, Some("09:05"), "Today 9:05am", Overdue),
            (None, today, Some("23:55"), "Today 11:55pm", Soon),
            (None, day(2026, 12, 11), Some("10:00"), "Tomorrow 10:00am", Soon),
            (None, day(2026, 12, 9), Some("10:00"), "Yesterday", Overdue),
            (None, day(2026, 12, 12), Some("10:00"), "Saturday", Normal),
            (None, day(2026, 12, 22), Some("09:00"), "Dec 22", Normal),
            (None, day(2027, 1, 19), Some("10:00"), "Jan 19, 2027", Normal),
            (Some(day(2026, 12, 12)), day(2026, 12, 16), None, "Dec 12 – 16", Normal),
            (Some(day(2026, 12, 20)), day(2026, 12, 24), None, "Dec 20 – 24", Normal),
            (Some(day(2026, 11, 28)), day(2026, 12, 16), None, "Nov 28 – Dec 16", Normal),
            (Some(day(2026, 12, 9)), day(2026, 12, 11), None, "Dec 9 – 11", Soon),
            (Some(day(2026, 12, 1)), day(2026, 12, 9), None, "Dec 1 – 9", Overdue),
            (Some(day(2026, 12, 7)), today, None, "Dec 7 – Today", Soon),
            (Some(today), day(2026, 12, 14), None, "Today – Dec 14", Normal),
            (Some(today), day(2026, 12, 11), None, "Today – Dec 11", Soon),
            (Some(today), today, None, "Today", Soon),
            (Some(day(2026, 12, 7)), day(2026, 12, 14), Some("17:30"), "Dec 7 – 14", Normal),
            (Some(day(2026, 12, 7)), today, Some("23:50"), "Dec 7 – Today 11:50pm", Soon),
            (Some(today), day(2026, 12, 11), Some("10:00"), "Today – Dec 11 10:00am", Soon),
            (Some(day(2026, 10, 31)), day(2027, 1, 19), None, "Oct 31, 2026 – Jan 19, 2027", Normal),
            (Some(day(2027, 1, 5)), day(2027, 1, 19), None, "Jan 5, 2027 – Jan 19, 2027", Normal),
            (Some(day(2027, 1, 5)), day(2027, 2, 19), None, "Jan 5, 2027 – Feb 19, 2027", Normal),
            (Some(day(2025, 12, 20)), day(2026, 12, 24), None, "Dec 20, 2025 – Dec 24, 2026", Normal),
            (Some(day(2026, 12, 1)), day(2027, 12, 10), None, "Dec 1, 2026 – Dec 10, 2027", Normal),
            (Some(day(2025, 11, 20)), day(2025, 12, 24), None, "Nov 20, 2025 – Dec 24, 2025", Overdue),
            (Some(day(2025, 12, 20)), today, None, "Dec 20, 2025 – Today", Soon),
        ];
        for (start, due, clock, want, tone) in rows {
            let start_s = start.map(ymd);
            let (due_on, due_at) = match clock {
                Some(c) => (None, Some(at(*due, c))),
                None => (Some(ymd(*due)), None),
            };
            let got = due_parts(start_s.as_deref(), due_on.as_deref(), due_at.as_deref(), &EN, Lang::En, now, TimeShown::TodayTomorrow).unwrap();
            assert_eq!((got.one_line().as_str(), got.tone), (*want, *tone), "start {start:?} due {due} {clock:?}");
        }
    }

    /// 시각이 붙은 마감은 UTC 가 아니라 로컬 날짜로 센다(자정 근처에서 하루가 밀리지 않는다).
    #[test]
    fn due_at_near_midnight_uses_the_local_date() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        let noon = today.and_hms_opt(12, 0, 0).unwrap();
        for (hhmm, want, tone) in [("00:30", "Today 12:30am", DueTone::Overdue), ("23:30", "Today 11:30pm", DueTone::Soon)] {
            let due_at = combine_due_at(today, hhmm).unwrap();
            assert_eq!(parse(&due_at), Some(today), "{hhmm}: {due_at}");
            let got = due_parts(None, None, Some(&due_at), &EN, Lang::En, noon, TimeShown::TodayTomorrow).unwrap();
            assert_eq!((got.one_line().as_str(), got.tone), (want, tone), "{hhmm}");
        }
    }

    /// 한국어는 웹을 못 쟀다. 영어 규칙을 그대로 옮긴다(같은 달이면 끝은 "N일").
    #[test]
    fn korean_ranges_follow_the_same_rules() {
        let now = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap().and_hms_opt(12, 0, 0).unwrap();
        let one = |st: &str, due: &str| due_parts(Some(st), Some(due), None, &KO, Lang::Ko, now, TimeShown::TodayTomorrow).unwrap().one_line();
        assert_eq!(one("2026-12-12", "2026-12-16"), "12월 12일 – 16일");
        assert_eq!(one("2026-11-28", "2026-12-16"), "11월 28일 – 12월 16일");
        assert_eq!(one("2026-12-07", "2026-12-10"), "12월 7일 – 오늘");
        assert_eq!(one("2026-10-31", "2027-01-19"), "2026년 10월 31일 – 2027년 1월 19일");
        // 패널(추정): 시각은 항상 붙는다
        let due_at = combine_due_at(NaiveDate::from_ymd_opt(2026, 12, 22).unwrap(), "09:00").unwrap();
        assert_eq!(range_label(None, None, Some(&due_at), &EN, Lang::En, now).unwrap().0, "Dec 22 9:00am");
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
