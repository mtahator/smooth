//! "time in tokyo", "ساعت لندن": which city is meant, and the name Windows has for its time zone.
use crate::persian;

pub struct City {
    pub name: &'static str,
    other: &'static [&'static str],
    pub zone: &'static str,
}
const fn city(name: &'static str, other: &'static [&'static str], zone: &'static str) -> City {
    City { name, other, zone }
}

const CITIES: &[City] = &[
    city("Tehran", &["تهران", "iran", "ایران"], "Iran Standard Time"),
    city("London", &["لندن", "uk", "انگلیس"], "GMT Standard Time"),
    city("Paris", &["پاریس", "france", "فرانسه"], "Romance Standard Time"),
    city("Berlin", &["برلین", "germany", "آلمان"], "W. Europe Standard Time"),
    city("Amsterdam", &["آمستردام", "هلند"], "W. Europe Standard Time"),
    city("Rome", &["رم", "ایتالیا"], "W. Europe Standard Time"),
    city("Madrid", &["مادرید", "اسپانیا"], "Romance Standard Time"),
    city("Warsaw", &["warszawa", "ورشو", "لهستان", "poland"], "Central European Standard Time"),
    city("Stockholm", &["استکهلم", "سوئد"], "W. Europe Standard Time"),
    city("Moscow", &["مسکو", "روسیه"], "Russian Standard Time"),
    city("Istanbul", &["استانبول", "ترکیه", "turkey"], "Turkey Standard Time"),
    city("Dubai", &["دبی", "امارات", "uae"], "Arabian Standard Time"),
    city("Kabul", &["کابل"], "Afghanistan Standard Time"),
    city("Delhi", &["mumbai", "دهلی", "هند", "india"], "India Standard Time"),
    city("Beijing", &["shanghai", "پکن", "چین", "china"], "China Standard Time"),
    city("Tokyo", &["توکیو", "ژاپن", "japan"], "Tokyo Standard Time"),
    city("Seoul", &["سئول", "کره"], "Korea Standard Time"),
    city("Singapore", &["سنگاپور"], "Singapore Standard Time"),
    city("Sydney", &["سیدنی", "استرالیا"], "AUS Eastern Standard Time"),
    city("New York", &["nyc", "نیویورک"], "Eastern Standard Time"),
    city("Toronto", &["تورنتو", "کانادا"], "Eastern Standard Time"),
    city("Chicago", &["شیکاگو"], "Central Standard Time"),
    city("Los Angeles", &["san francisco", "لسآنجلس", "لس آنجلس", "کالیفرنیا"], "Pacific Standard Time"),
    city("Vancouver", &["ونکوور"], "Pacific Standard Time"),
    city("UTC", &["gmt"], "UTC"),
];

pub fn ask(query: &str) -> Option<&'static City> {
    let q = persian::fold(query).to_lowercase();
    let q = q.trim().trim_end_matches('?').trim();
    let rest = ["time in ", "time at ", "ساعت در ", "ساعت به وقت ", "ساعت الان ", "ساعت "]
        .iter()
        .find_map(|w| q.strip_prefix(w))
        .or_else(|| q.strip_suffix(" time"))?
        .trim();
    let rest = rest.strip_suffix(" چنده").or_else(|| rest.strip_suffix(" چند است")).unwrap_or(rest).trim();
    CITIES.iter().find(|c| c.name.eq_ignore_ascii_case(rest) || c.other.contains(&rest))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_cities() {
        let n = |q: &str| ask(q).map(|c| c.name);
        assert_eq!(n("time in tokyo"), Some("Tokyo"));
        assert_eq!(n("New York time"), Some("New York"));
        assert_eq!(n("ساعت لندن چنده؟"), Some("London"));
        assert_eq!(n("ساعت ۵"), None);
        assert_eq!(n("screen time"), None);
    }
}
