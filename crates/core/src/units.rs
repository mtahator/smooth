//! `12 km to mi`, `100 km/h به m/s`: units and what they are made of, so that compound ones work too.
use crate::{calc, persian};

/// Length, mass, time, temperature, data, angle.
type Dim = [i8; 6];
const L: Dim = [1, 0, 0, 0, 0, 0];
const M: Dim = [0, 1, 0, 0, 0, 0];
const T: Dim = [0, 0, 1, 0, 0, 0];
const K: Dim = [0, 0, 0, 1, 0, 0];
const D: Dim = [0, 0, 0, 0, 1, 0];
const A: Dim = [0, 0, 0, 0, 0, 1];
const AREA: Dim = [2, 0, 0, 0, 0, 0];
const VOLUME: Dim = [3, 0, 0, 0, 0, 0];
const SPEED: Dim = [1, 0, -1, 0, 0, 0];
const FORCE: Dim = [1, 1, -2, 0, 0, 0];
const ENERGY: Dim = [2, 1, -2, 0, 0, 0];
const POWER: Dim = [2, 1, -3, 0, 0, 0];
const PRESSURE: Dim = [-1, 1, -2, 0, 0, 0];
const RATE: Dim = [0, 0, -1, 0, 1, 0];
const FREQ: Dim = [0, 0, -1, 0, 0, 0];

/// Names (the first is how it is written back), size in base units, where its zero lies.
type Unit = (&'static [&'static str], f64, f64, Dim);
const UNITS: &[Unit] = &[
    (&["m", "meter", "meters", "metre", "metres", "متر"], 1.0, 0.0, L),
    (&["km", "kilometer", "kilometers", "kilometre", "kilometres", "کیلومتر"], 1000.0, 0.0, L),
    (&["cm", "centimeter", "centimeters", "سانت", "سانتی", "سانتیمتر"], 0.01, 0.0, L),
    (&["mm", "millimeter", "millimeters", "میلیمتر", "میلی"], 0.001, 0.0, L),
    (&["um", "µm", "micron", "میکرون"], 1e-6, 0.0, L),
    (&["nm", "nanometer", "nanometers", "نانومتر"], 1e-9, 0.0, L),
    (&["mi", "mile", "miles", "مایل"], 1609.344, 0.0, L),
    (&["yd", "yard", "yards", "یارد"], 0.9144, 0.0, L),
    (&["ft", "foot", "feet", "فوت"], 0.3048, 0.0, L),
    (&["in", "inch", "inches", "اینچ"], 0.0254, 0.0, L),
    (&["nmi"], 1852.0, 0.0, L),
    (&["kg", "kilo", "kilos", "kilogram", "kilograms", "کیلو", "کیلوگرم"], 1.0, 0.0, M),
    (&["g", "gram", "grams", "گرم"], 0.001, 0.0, M),
    (&["mg", "milligram", "milligrams", "میلیگرم"], 1e-6, 0.0, M),
    (&["t", "tonne", "tonnes", "ton", "tons", "تن"], 1000.0, 0.0, M),
    (&["lb", "lbs", "pound", "pounds", "پوند"], 0.453_592_37, 0.0, M),
    (&["oz", "ounce", "ounces", "اونس"], 0.028_349_523_125, 0.0, M),
    (&["مثقال"], 0.004_608, 0.0, M),
    (&["s", "sec", "secs", "second", "seconds", "ثانیه"], 1.0, 0.0, T),
    (&["ms", "millisecond", "milliseconds"], 0.001, 0.0, T),
    (&["min", "mins", "minute", "minutes", "دقیقه"], 60.0, 0.0, T),
    (&["h", "hr", "hrs", "hour", "hours", "ساعت"], 3600.0, 0.0, T),
    (&["day", "days", "روز"], 86_400.0, 0.0, T),
    (&["week", "weeks", "هفته"], 604_800.0, 0.0, T),
    (&["month", "months", "ماه"], 2_629_746.0, 0.0, T),
    (&["year", "years", "yr", "سال"], 31_556_952.0, 0.0, T),
    (&["°C", "c", "celsius", "°c", "سانتیگراد", "سلسیوس"], 1.0, 273.15, K),
    (&["°F", "f", "fahrenheit", "°f", "فارنهایت"], 5.0 / 9.0, 459.67 * 5.0 / 9.0, K),
    (&["K", "k", "kelvin", "کلوین"], 1.0, 0.0, K),
    (&["B", "byte", "bytes", "بایت"], 1.0, 0.0, D),
    (&["bit", "bits", "بیت"], 0.125, 0.0, D),
    (&["KB", "kb", "kilobyte", "kilobytes", "کیلوبایت"], 1e3, 0.0, D),
    (&["MB", "mb", "megabyte", "megabytes", "مگابایت", "مگ"], 1e6, 0.0, D),
    (&["GB", "gb", "gigabyte", "gigabytes", "گیگابایت", "گیگ"], 1e9, 0.0, D),
    (&["TB", "tb", "terabyte", "terabytes", "ترابایت", "ترا"], 1e12, 0.0, D),
    (&["KiB", "kib"], 1024.0, 0.0, D),
    (&["MiB", "mib"], 1_048_576.0, 0.0, D),
    (&["GiB", "gib"], 1_073_741_824.0, 0.0, D),
    (&["TiB", "tib"], 1_099_511_627_776.0, 0.0, D),
    (&["Mbit", "mbit", "مگابیت"], 125_000.0, 0.0, D),
    (&["Gbit", "gbit", "گیگابیت"], 125_000_000.0, 0.0, D),
    (&["Mbps", "mbps"], 125_000.0, 0.0, RATE),
    (&["Gbps", "gbps"], 125_000_000.0, 0.0, RATE),
    (&["rad", "radian", "radians", "رادیان"], 1.0, 0.0, A),
    (&["°", "deg", "degree", "degrees", "درجه"], std::f64::consts::PI / 180.0, 0.0, A),
    (&["ha", "hectare", "hectares", "هکتار"], 10_000.0, 0.0, AREA),
    (&["acre", "acres"], 4046.856_422_4, 0.0, AREA),
    (&["L", "l", "liter", "liters", "litre", "litres", "لیتر"], 0.001, 0.0, VOLUME),
    (&["mL", "ml", "milliliter", "milliliters", "سیسی", "cc"], 1e-6, 0.0, VOLUME),
    (&["gal", "gallon", "gallons", "گالن"], 0.003_785_411_784, 0.0, VOLUME),
    (&["cup", "cups", "لیوان", "پیمانه"], 0.000_24, 0.0, VOLUME),
    (&["tbsp"], 0.000_015, 0.0, VOLUME),
    (&["tsp"], 0.000_005, 0.0, VOLUME),
    (&["kph", "kmh"], 1000.0 / 3600.0, 0.0, SPEED),
    (&["mph"], 0.447_04, 0.0, SPEED),
    (&["kn", "knot", "knots", "گره"], 1852.0 / 3600.0, 0.0, SPEED),
    (&["N", "newton", "newtons", "نیوتن"], 1.0, 0.0, FORCE),
    (&["J", "j", "joule", "joules", "ژول"], 1.0, 0.0, ENERGY),
    (&["kJ", "kj"], 1000.0, 0.0, ENERGY),
    (&["cal", "calorie", "calories", "کالری"], 4.184, 0.0, ENERGY),
    (&["kcal", "کیلوکالری"], 4184.0, 0.0, ENERGY),
    (&["Wh", "wh"], 3600.0, 0.0, ENERGY),
    (&["kWh", "kwh"], 3_600_000.0, 0.0, ENERGY),
    (&["W", "w", "watt", "watts", "وات"], 1.0, 0.0, POWER),
    (&["kW", "kw", "کیلووات"], 1000.0, 0.0, POWER),
    (&["MW", "مگاوات"], 1e6, 0.0, POWER),
    (&["hp", "اسببخار"], 745.699_871_582_270_2, 0.0, POWER),
    (&["Pa", "pa", "pascal", "پاسکال"], 1.0, 0.0, PRESSURE),
    (&["kPa", "kpa"], 1000.0, 0.0, PRESSURE),
    (&["MPa", "mpa"], 1e6, 0.0, PRESSURE),
    (&["bar", "بار"], 1e5, 0.0, PRESSURE),
    (&["atm", "اتمسفر"], 101_325.0, 0.0, PRESSURE),
    (&["psi"], 6_894.757_293_168, 0.0, PRESSURE),
    (&["mmHg", "mmhg"], 133.322_387_415, 0.0, PRESSURE),
    (&["Hz", "hz", "hertz", "هرتز"], 1.0, 0.0, FREQ),
    (&["kHz", "khz"], 1e3, 0.0, FREQ),
    (&["MHz", "mhz"], 1e6, 0.0, FREQ),
    (&["GHz", "ghz", "گیگاهرتز"], 1e9, 0.0, FREQ),
];

fn unit(name: &str) -> Option<&'static Unit> {
    // As written first, so that `MB` and `Mbit` or `K` and `k` stay apart.
    UNITS.iter().find(|u| u.0.contains(&name)).or_else(|| {
        let low = name.to_lowercase();
        UNITS.iter().find(|u| u.0.iter().any(|n| *n == low))
    })
}

struct Made {
    k: f64,
    zero: f64,
    dim: Dim,
    name: String,
}

/// `km/h`, `kg*m/s^2`, `m²`, "متر مربع", "کیلومتر بر ساعت".
fn parse_unit(words: &str) -> Option<Made> {
    let s = words
        .replace('²', "^2")
        .replace('³', "^3")
        .replace("متر مربع", "متر^2")
        .replace("متر مکعب", "متر^3")
        .replace("square meters", "m^2")
        .replace("square meter", "m^2")
        .replace("cubic meters", "m^3")
        .replace("cubic meter", "m^3")
        .replace(" per ", "/")
        .replace(" بر ", "/")
        .replace(" در ", "/")
        .replace("اسب بخار", "اسببخار")
        .replace("سانتی متر", "سانتیمتر")
        .replace("سانتی گراد", "سانتیگراد")
        .replace("کیلو متر", "کیلومتر")
        .replace("کیلو گرم", "کیلوگرم");
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut made = Made { k: 1.0, zero: 0.0, dim: [0; 6], name: String::new() };
    let mut sign = 1i8;
    let mut rest = s;
    let mut count = 0;
    loop {
        let cut = rest.find(['*', '/', '·']);
        let (part, next) = match cut {
            Some(i) => (&rest[..i], rest[i..].chars().next()),
            None => (rest, None),
        };
        let (base, power) = part.trim().split_once('^').unwrap_or((part.trim(), "1"));
        let power: i8 = power.trim().parse().ok().filter(|p| (-4..=4).contains(p))?;
        let u = unit(base.trim())?;
        let p = power * sign;
        made.k *= u.1.powi(p as i32);
        for (d, x) in made.dim.iter_mut().zip(u.3) {
            *d = d.saturating_add(x.saturating_mul(p));
        }
        made.zero = u.2;
        made.name.push_str(u.0[0]);
        if power != 1 {
            made.name.push_str(match power {
                2 => "²",
                3 => "³",
                _ => "^n",
            });
        }
        count += 1;
        let Some(op) = next else { break };
        made.name.push(op);
        if op == '/' {
            sign = -1;
        }
        rest = &rest[cut.unwrap_or(0) + op.len_utf8()..];
    }
    // A zero of its own only means something for a temperature by itself.
    if count > 1 || made.dim != K {
        made.zero = 0.0;
    }
    Some(made)
}

/// The number in front, which may be a sum, and what follows it.
fn amount(s: &str) -> (f64, &str) {
    let end = s.find(|c: char| !(c.is_ascii_digit() || "+-*/.,()^ ".contains(c))).unwrap_or(s.len());
    let head = s[..end].trim().trim_end_matches(['*', '/', '(', '^']);
    if head.is_empty() {
        return (1.0, s);
    }
    let v = head.replace(',', "").parse::<f64>().ok().or_else(|| calc::eval(head));
    match v {
        Some(v) => (v, s[end..].trim()),
        None => (1.0, s),
    }
}

/// What was asked, and the answer: `("12 km", "7.4564 mi")`.
pub fn convert(query: &str) -> Option<(String, String)> {
    let q = persian::fold(query);
    let q = q.trim().trim_end_matches(['?', '=']).trim();
    let words: Vec<&str> = q.split_whitespace().collect();
    // The last separator for which both sides make sense: "10 in to cm" is about inches.
    for i in (1..words.len()).rev() {
        if !["to", "in", "as", "به", "->", "=", "چند"].contains(&words[i]) {
            continue;
        }
        let left = words[..i].join(" ");
        let mut right = &words[i + 1..];
        if right.last().is_some_and(|w| ["است", "میشه", "میشود", "می‌شه"].contains(w)) {
            right = &right[..right.len() - 1];
        }
        if right.first() == Some(&"چند") {
            right = &right[1..];
        }
        let (n, from) = amount(&left);
        // Something must be said to be converted.
        let (Some(a), Some(b)) = (parse_unit(from), parse_unit(&right.join(" "))) else { continue };
        if a.dim != b.dim {
            continue;
        }
        let v = (n * a.k + a.zero - b.zero) / b.k;
        if !v.is_finite() {
            return None;
        }
        return Some((format!("{} {}", show(n), a.name), format!("{} {}", show(v), b.name)));
    }
    None
}

/// Enough digits to be of use, no more.
pub fn show(v: f64) -> String {
    let a = v.abs();
    if a != 0.0 && !(1e-6..1e15).contains(&a) {
        return format!("{v:.4e}");
    }
    let places = if a >= 1000.0 {
        2
    } else if a >= 1.0 {
        4
    } else {
        8
    };
    let s = format!("{v:.places$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converts() {
        let ok = |q: &str, a: &str| assert_eq!(convert(q).map(|r| r.1).as_deref(), Some(a), "{q}");
        ok("12 km to mi", "7.4565 mi");
        ok("10 in to cm", "25.4 cm");
        ok("5cm in in", "1.9685 in");
        ok("100 c to f", "212 °F");
        ok("-40 f in c", "-40 °C");
        ok("36 km/h to m/s", "10 m/s");
        ok("۵ کیلو به پوند", "11.0231 lb");
        ok("۲ ساعت چند دقیقه", "120 min");
        ok("1 kg*m/s^2 to N", "1 N");
        ok("100 کیلومتر بر ساعت به mph", "62.1371 mph");
        ok("1 GiB to MB", "1073.74 MB");
        ok("2 متر مربع به ft^2", "21.5278 ft²");
        ok("km to m", "1000 m");
        for bad in ["5 km to kg", "go to sleep", "12", "a in b", "5 to 6"] {
            assert_eq!(convert(bad), None, "{bad}");
        }
    }
}
