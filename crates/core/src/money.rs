//! `100 usd to eur`, `۲۰ دلار به تومان`: what was asked. The rates come from outside.
use crate::persian;

const NAMES: &[(&str, &[&str])] = &[
    ("USD", &["$", "usd", "dollar", "dollars", "دلار"]),
    ("EUR", &["€", "eur", "euro", "euros", "یورو"]),
    ("GBP", &["£", "gbp", "sterling", "پوندانگلیس"]),
    // "تومان" is no code of its own: a tenth of a rial.
    ("IRT", &["irt", "toman", "tomans", "تومان", "تومن"]),
    ("IRR", &["irr", "rial", "rials", "ریال"]),
    ("AED", &["aed", "dirham", "درهم"]),
    ("TRY", &["try", "lira", "لیر"]),
    ("PLN", &["pln", "zł", "zl", "zloty", "złoty", "زلوتی"]),
    ("CHF", &["chf", "franc", "فرانک"]),
    ("CAD", &["cad"]),
    ("AUD", &["aud"]),
    ("JPY", &["¥", "jpy", "yen", "ین"]),
    ("CNY", &["cny", "yuan", "یوان"]),
    ("INR", &["inr", "rupee", "روپیه"]),
    ("RUB", &["rub", "ruble", "روبل"]),
    ("SEK", &["sek"]),
    ("NOK", &["nok"]),
    ("IQD", &["iqd", "دینار"]),
];

fn code(word: &str) -> Option<&'static str> {
    let w = word.to_lowercase();
    NAMES.iter().find(|n| n.1.contains(&w.as_str())).map(|n| n.0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub amount: f64,
    pub from: &'static str,
    pub to: &'static str,
}

pub fn parse(query: &str) -> Option<Ask> {
    let mut q = persian::fold(query).replace("پوند انگلیس", "پوندانگلیس").replace(" هزار", "000").replace(" میلیون", "000000");
    // `$20` and `20$` alike.
    for sign in ["$", "€", "£", "¥"] {
        q = q.replace(sign, &format!(" {sign} "));
    }
    let words: Vec<&str> = q.split_whitespace().filter(|w| !["to", "in", "as", "به", "->", "=", "چند", "?", "است", "میشه"].contains(w)).collect();
    let mut amount = None;
    let mut codes = vec![];
    for w in &words {
        if let Some(c) = code(w) {
            codes.push(c);
        } else if let Ok(v) = w.replace(',', "").parse::<f64>() {
            if amount.replace(v).is_some() {
                return None;
            }
        } else {
            return None;
        }
    }
    let [from, to] = codes[..] else { return None };
    let amount = amount.unwrap_or(1.0);
    (amount.is_finite() && from != to).then_some(Ask { amount, from, to })
}

/// `rates` says how many of a currency one US dollar buys.
pub fn convert(a: &Ask, rates: impl Fn(&str) -> Option<f64>) -> Option<f64> {
    let per_dollar = |c: &str| match c {
        "USD" => Some(1.0),
        "IRT" => rates("IRR").map(|r| r / 10.0),
        c => rates(c),
    };
    let (f, t) = (per_dollar(a.from)?, per_dollar(a.to)?);
    (f > 0.0).then(|| a.amount / f * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asks() {
        let p = |q: &str| parse(q).map(|a| (a.amount, a.from, a.to));
        assert_eq!(p("100 usd to eur"), Some((100.0, "USD", "EUR")));
        assert_eq!(p("$20 in toman"), Some((20.0, "USD", "IRT")));
        assert_eq!(p("۲۰ دلار به تومان"), Some((20.0, "USD", "IRT")));
        assert_eq!(p("۲ میلیون تومان چند دلار"), Some((2_000_000.0, "IRT", "USD")));
        assert_eq!(p("euro to pln"), Some((1.0, "EUR", "PLN")));
        for bad in ["5 km to mi", "usd", "try to sleep", "10 usd"] {
            assert_eq!(p(bad), None, "{bad}");
        }
        let v = convert(&parse("10 usd to toman").expect("asks"), |c| (c == "IRR").then_some(420_000.0));
        assert_eq!(v, Some(420_000.0));
    }
}
