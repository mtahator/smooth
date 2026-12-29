//! What is typed in Persian, turned into what the rest understands.

/// Persian and Arabic digits and signs as their Latin ones.
pub fn digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            '٫' => '.',
            '٬' => ',',
            '٪' => '%',
            '؟' => '?',
            _ => c,
        })
        .collect()
}

/// One spelling for every word: Arabic forms of letters as Persian ones, and no half spaces.
pub fn fold(s: &str) -> String {
    digits(s)
        .chars()
        .filter_map(|c| match c {
            'ي' => Some('ی'),
            'ك' => Some('ک'),
            'أ' | 'إ' => Some('ا'),
            '\u{200c}' | '\u{200f}' | '\u{200e}' | 'ـ' => None,
            _ => Some(c),
        })
        .collect()
}

const DAYS: [(&str, &str); 7] =
    [("دوشنبه", "monday"), ("سهشنبه", "tuesday"), ("چهارشنبه", "wednesday"), ("پنجشنبه", "thursday"), ("جمعه", "friday"), ("شنبه", "saturday"), ("یکشنبه", "sunday")];

/// Half of the day said after a time: true for the afternoon.
fn half(w: &str) -> Option<bool> {
    match w {
        "صبح" | "بامداد" => Some(false),
        "عصر" | "شب" | "بعدازظهر" | "ظهر" => Some(true),
        _ => None,
    }
}

fn hours(tok: &str) -> Option<(i64, i64)> {
    let (h, m) = tok.split_once(':').unwrap_or((tok, "00"));
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some((h, m))
}

/// The days and times of a sentence in the words of `quickadd`, everything else as it was.
pub fn dates(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let plain: Vec<String> = words.iter().map(|w| fold(w)).collect();
    let mut out: Vec<String> = vec![];
    let at = |i: usize| plain.get(i).map_or("", String::as_str);
    let mut i = 0;
    while i < words.len() {
        let w = at(i);
        // "سه شنبه", "پنج شنبه", "پس فردا": two words for one.
        let joined = format!("{w}{}", at(i + 1));
        if w == "پسفردا" || joined == "پسفردا" {
            out.push("pojutrze".into());
            i += if w == "پسفردا" { 1 } else { 2 };
            continue;
        }
        if let Some((_, day)) = DAYS.iter().find(|d| d.0 == w || (d.0 == joined && !at(i + 1).is_empty())) {
            let two = !DAYS.iter().any(|d| d.0 == w);
            if out.last().is_some_and(|l| l == "روز" || l == "تا") {
                out.pop();
            }
            out.push((*day).into());
            i += if two { 2 } else { 1 };
            continue;
        }
        match w {
            "امروز" => out.push("today".into()),
            "فردا" => out.push("tomorrow".into()),
            // "ساعت ۵", "ساعت ۵ و نیم عصر"
            "ساعت" if hours(at(i + 1)).is_some() => {
                let (mut h, mut m) = hours(at(i + 1)).unwrap_or_default();
                let mut j = i + 2;
                if at(j) == "و" && (at(j + 1) == "نیم" || at(j + 1) == "ربع") {
                    m = if at(j + 1) == "نیم" { 30 } else { 15 };
                    j += 2;
                }
                if let Some(pm) = half(at(j)) {
                    if pm && h < 12 {
                        h += 12;
                    }
                    j += 1;
                }
                out.push(format!("{h}:{m:02}"));
                i = j;
                continue;
            }
            _ => match (hours(w), half(at(i + 1))) {
                // "۵ عصر"
                (Some((mut h, m)), Some(pm)) if h <= 12 => {
                    if pm && h < 12 {
                        h += 12;
                    }
                    out.push(format!("{h}:{m:02}"));
                    i += 2;
                    continue;
                }
                _ => out.push(words[i].into()),
            },
        }
        i += 1;
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_days_and_times() {
        for (a, b) in [
            ("دندانپزشک فردا ساعت ۵ عصر", "دندانپزشک tomorrow 17:00"),
            ("گزارش تا جمعه", "گزارش friday"),
            ("کلاس سه شنبه ساعت ۹ و نیم", "کلاس tuesday 9:30"),
            ("خرید ساعت", "خرید ساعت"),
            ("جلسه پس‌فردا ۱۰ صبح", "جلسه pojutrze 10:00"),
        ] {
            assert_eq!(dates(a), b, "{a}");
        }
    }
}
