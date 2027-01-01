//! Notification-area clock, with the long date as its tooltip. Like XP's, it follows the
//! locale: the time is its short format without seconds ("3:07 PM" in en_US, "15:07" in
//! en_GB), from glibc's `T_FMT`.

use std::ffi::CStr;

use gtk::glib;
use gtk::prelude::*;

pub fn new() -> gtk::Label {
    let label = gtk::Label::builder().css_classes(["clock"]).build();
    // GTK has called setlocale by now, so nl_langinfo answers for the session's LC_TIME.
    let time = time_format(&langinfo(libc::T_FMT), &langinfo(libc::T_FMT_AMPM));
    let date = long_date_format(&langinfo(libc::D_FMT));
    update(&label, &time, &date);
    glib::timeout_add_seconds_local(1, {
        let label = label.downgrade();
        move || match label.upgrade() {
            Some(label) => {
                update(&label, &time, &date);
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        }
    });
    label
}

fn update(label: &gtk::Label, time: &str, date: &str) {
    let Ok(now) = glib::DateTime::now_local() else {
        return;
    };
    if let Ok(text) = now.format(time) {
        label.set_text(&text);
    }
    if let Ok(text) = now.format(date) {
        label.set_tooltip_text(Some(&text));
    }
}

/// A time as XP writes it in full: the long date, then the time with its seconds.
pub fn long_date_and_time(at: &glib::DateTime) -> String {
    let date = long_date_format(&langinfo(libc::D_FMT));
    let time = full_time_format(&langinfo(libc::T_FMT), &langinfo(libc::T_FMT_AMPM));
    at.format(&format!("{date}, {time}"))
        .map(Into::into)
        .unwrap_or_default()
}

/// The same in short, as a list's columns have it: the short date, and the time without seconds.
pub fn short_date_and_time(at: &glib::DateTime) -> String {
    let date = short_date_format(&langinfo(libc::D_FMT));
    let time = time_format(&langinfo(libc::T_FMT), &langinfo(libc::T_FMT_AMPM));
    at.format(&format!("{date} {time}"))
        .map(Into::into)
        .unwrap_or_default()
}

fn langinfo(item: libc::nl_item) -> String {
    // SAFETY: nl_langinfo returns a NUL-terminated string that stays valid until the next
    // setlocale, and we copy it at once.
    unsafe { CStr::from_ptr(libc::nl_langinfo(item)) }
        .to_string_lossy()
        .into_owned()
}

/// A strftime format split into conversions ("%H", "%-I") and the literal text between them.
fn tokens(format: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            let mut conv = String::from('%');
            for c in chars.by_ref() {
                conv.push(c);
                if (c.is_ascii_alphabetic() && c != 'E' && c != 'O') || c == '%' {
                    break;
                }
            }
            out.push(conv);
        } else {
            match out.last_mut() {
                Some(lit) if !lit.starts_with('%') => lit.push(c),
                _ => out.push(c.to_string()),
            }
        }
    }
    out
}

fn conversion(token: &str) -> Option<char> {
    token.strip_prefix('%').and_then(|c| c.chars().last())
}

/// XP's time format, the locale's own. XP's 12-hour formats don't pad the hour ("h:mm:ss tt").
fn full_time_format(t_fmt: &str, t_fmt_ampm: &str) -> String {
    time_tokens(t_fmt, t_fmt_ampm).concat()
}

fn time_tokens(t_fmt: &str, t_fmt_ampm: &str) -> Vec<String> {
    tokens(t_fmt)
        .into_iter()
        .flat_map(|t| match conversion(&t) {
            Some('T') => tokens("%H:%M:%S"),
            Some('r') => tokens(t_fmt_ampm),
            _ => vec![t],
        })
        .map(|t| match conversion(&t) {
            Some('I' | 'l') => "%-I".to_string(),
            _ => t,
        })
        .collect()
}

/// XP's clock format (GetTimeFormat with TIME_NOSECONDS): the time format without its seconds
/// and their separator.
fn time_format(t_fmt: &str, t_fmt_ampm: &str) -> String {
    let mut out = time_tokens(t_fmt, t_fmt_ampm);
    if let Some(i) = out.iter().position(|t| conversion(t) == Some('S')) {
        let separator = |t: &String| !t.starts_with('%') && !t.chars().any(char::is_alphanumeric);
        if i > 0 && separator(&out[i - 1]) {
            // "%H:%M:%S" → "%H:%M"; "%I:%M:%S %p" → "%I:%M %p"
            out.drain(i - 1..=i);
        } else if out.get(i + 1).is_some_and(|t| !t.starts_with('%')) {
            // "%H時%M分%S秒" → "%H時%M分"
            out.drain(i..=i + 1);
        } else {
            out.remove(i);
        }
    }
    out.concat()
}

/// The tooltip's long date. glibc has no long date format, so it's built from the order of
/// the short one, as English locales write it in XP: day first is en-GB's "dd MMMM yyyy",
/// month first en-US's "dddd, MMMM dd, yyyy". Other orders show the short date.
fn long_date_format(d_fmt: &str) -> String {
    let order: String = tokens(d_fmt)
        .iter()
        .flat_map(|t| match conversion(t) {
            Some('D') => vec!['m', 'd', 'y'],
            Some('F') => vec!['y', 'm', 'd'],
            Some('d' | 'e') => vec!['d'],
            Some('m' | 'b' | 'B' | 'h') => vec!['m'],
            Some('y' | 'Y') => vec!['y'],
            _ => vec![],
        })
        .collect();
    match order.as_str() {
        "dmy" => "%d %B %Y".to_string(),
        "mdy" => "%A, %B %d, %Y".to_string(),
        _ => d_fmt.to_string(),
    }
}

/// XP's short date: the locale's own with the year in full, and month first, en-US's "M/d/yyyy".
fn short_date_format(d_fmt: &str) -> String {
    let tokens: Vec<String> = tokens(d_fmt)
        .iter()
        .flat_map(|t| match conversion(t) {
            Some('D') => tokens("%m/%d/%y"),
            Some('F') => tokens("%Y-%m-%d"),
            _ => vec![t.clone()],
        })
        .collect();
    let month_first = tokens.first().and_then(|t| conversion(t)) == Some('m');
    tokens
        .iter()
        .map(|t| match conversion(t) {
            Some('y') => "%Y",
            Some('m') if month_first => "%-m",
            Some('d') if month_first => "%-d",
            _ => t,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_dates() {
        assert_eq!(short_date_format("%d/%m/%y"), "%d/%m/%Y");
        assert_eq!(short_date_format("%m/%d/%Y"), "%-m/%-d/%Y");
        assert_eq!(short_date_format("%d.%m.%Y"), "%d.%m.%Y");
        assert_eq!(short_date_format("%F"), "%Y-%m-%d");
    }

    #[test]
    fn times() {
        let ampm = "%I:%M:%S %p";
        assert_eq!(time_format("%r", ampm), "%-I:%M %p"); // en_US
        assert_eq!(time_format("%T", ampm), "%H:%M"); // en_GB, de_DE, C
        assert_eq!(time_format("%H.%M.%S", ampm), "%H.%M"); // fi_FI
        assert_eq!(time_format("%H時%M分%S秒", ampm), "%H時%M分"); // ja_JP
        assert_eq!(time_format("%l:%M:%S %p %Z", ampm), "%-I:%M %p %Z");
    }

    #[test]
    fn times_with_seconds() {
        let ampm = "%I:%M:%S %p";
        assert_eq!(full_time_format("%r", ampm), "%-I:%M:%S %p"); // en_US
        assert_eq!(full_time_format("%T", ampm), "%H:%M:%S"); // en_GB
    }

    #[test]
    fn dates() {
        assert_eq!(long_date_format("%d/%m/%y"), "%d %B %Y"); // en_GB
        assert_eq!(long_date_format("%m/%d/%Y"), "%A, %B %d, %Y"); // en_US
        assert_eq!(long_date_format("%D"), "%A, %B %d, %Y");
        assert_eq!(long_date_format("%Y-%m-%d"), "%Y-%m-%d");
    }
}
