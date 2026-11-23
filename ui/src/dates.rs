//! Asana 식 마감일 표기와 색 구분.

use crate::i18n::{Lang, S};
use chrono::{Datelike, Local, NaiveDate};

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
    NaiveDate::parse_from_str(d.get(..10)?, "%Y-%m-%d").ok()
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
    let label = match diff {
        0 => s.today.to_string(),
        1 => s.tomorrow.to_string(),
        -1 => s.yesterday.to_string(),
        2..=6 => s.weekdays[d.weekday().num_days_from_monday() as usize].to_string(),
        _ => absolute(d, lang, now),
    };
    (label, tone)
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

/// 활동 피드의 상대 시각("3분 전", "어제", "11월 20일").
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
    let hours = mins / 60;
    if t.date_naive() == now.date_naive() {
        return if ko { format!("{hours}시간 전") } else if hours == 1 { "1 hour ago".into() } else { format!("{hours} hours ago") };
    }
    let clock = if ko {
        t.format("%p %-I:%M").to_string().replace("AM", "오전").replace("PM", "오후")
    } else {
        t.format("%-I:%M%P").to_string()
    };
    if (now.date_naive() - t.date_naive()).num_days() == 1 {
        return if ko { format!("어제 {clock}") } else { format!("Yesterday at {clock}") };
    }
    let day = absolute(t.date_naive(), lang, now.date_naive());
    if ko { format!("{day} {clock}") } else { format!("{day} at {clock}") }
}

/// 수신함 날짜 묶음 머리글
pub fn day_group(ts: &str, lang: Lang) -> String {
    let Ok(t) = chrono::DateTime::parse_from_rfc3339(ts) else { return String::new() };
    let d = t.with_timezone(&Local).date_naive();
    let today = today();
    let ko = lang == Lang::Ko;
    match (today - d).num_days() {
        0 => (if ko { "오늘" } else { "Today" }).into(),
        1 => (if ko { "어제" } else { "Yesterday" }).into(),
        2..=6 => (if ko { "이번 주" } else { "Earlier this week" }).into(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::KO;

    #[test]
    fn labels() {
        let now = NaiveDate::from_ymd_opt(2026, 11, 23).unwrap(); // 월요일
        assert_eq!(due_label("2026-11-23", &KO, Lang::Ko, now), ("오늘".into(), DueTone::Soon));
        assert_eq!(due_label("2026-11-24", &KO, Lang::Ko, now), ("내일".into(), DueTone::Soon));
        assert_eq!(due_label("2026-11-22", &KO, Lang::Ko, now), ("어제".into(), DueTone::Overdue));
        assert_eq!(due_label("2026-11-26", &KO, Lang::Ko, now).0, "목요일");
        assert_eq!(due_label("2026-12-25", &KO, Lang::Ko, now).0, "12월 25일");
        assert_eq!(due_label("2027-01-03", &KO, Lang::Ko, now).0, "2027년 1월 3일");
    }
}
