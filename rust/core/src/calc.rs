//! The launcher's calculator: sums, percentages and conversions.

const MAX_LENGTH: usize = 200;
const MAX_DEPTH: u8 = 40;

/// The result ready to show, or nothing if it was not a sum.
///
/// `comma` says how the language writes numbers: 1.548,8 or 1,548.8.
pub fn solve(entry: &str, comma: bool) -> Option<String> {
    if entry.len() > MAX_LENGTH {
        return None;
    }
    let t = entry.trim().to_lowercase();
    percentage(&t, comma).or_else(|| conversion(&t, comma)).or_else(|| sum(&t, comma))
}

fn number(s: &str, comma: bool) -> Option<f64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit() || b == b'.' || b == b',') {
        return None;
    }
    let s = match comma {
        false => s.replace(',', ""),
        // With a comma, points separate thousands: 1.280,5
        true if s.contains(',') => s.replace('.', "").replacen(',', ".", 1),
        true if in_thousands(s) => s.replace('.', ""),
        true => s.to_owned(),
    };
    s.parse().ok()
}

/// 1.000 or 1.234.567, the way `show` writes them, but not 0.125 nor 10.5.
fn in_thousands(s: &str) -> bool {
    let mut groups = s.split('.');
    let first = groups.next().unwrap_or_default();
    let mut rest = groups.peekable();
    (1..=3).contains(&first.len()) && !first.starts_with('0') && rest.peek().is_some() && rest.all(|g| g.len() == 3)
}

/// `1548.8` -> `1,548.8`, with four decimals at most.
fn show(v: f64, comma: bool) -> Option<String> {
    if !v.is_finite() {
        return None;
    }
    let (point, thousands) = if comma { (',', '.') } else { ('.', ',') };
    if v != 0.0 && !(1e-4..1e15).contains(&v.abs()) {
        return Some(format!("{v:.4e}").replace('.', &point.to_string()));
    }
    let text = format!("{v:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let (sign, text) = text.strip_prefix('-').map_or(("", text), |r| ("-", r));
    let (whole, decimal) = text.split_once('.').unwrap_or((text, ""));
    let mut r = String::from(if text == "0" { "" } else { sign });
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            r.push(thousands);
        }
        r.push(c);
    }
    if !decimal.is_empty() {
        r.push(point);
        r.push_str(decimal);
    }
    Some(r)
}

fn percentage(t: &str, comma: bool) -> Option<String> {
    let (p, rest) = t.split_once('%')?;
    let rest = rest.trim_start();
    let base = rest.strip_prefix("of ").or_else(|| rest.strip_prefix("de "))?;
    show(number(p.trim(), comma)? * number(base.trim(), comma)? / 100.0, comma)
}

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Distance(f64),
    Mass(f64),
    Data(f64),
    Time(f64),
    Volume(f64),
    Speed(f64),
    Celsius,
    Fahrenheit,
    Kelvin,
}

fn unit(s: &str) -> Option<Unit> {
    use Unit::*;
    Some(match s.trim_start_matches('°') {
        "mm" => Distance(0.001),
        "cm" => Distance(0.01),
        "m" | "meters" | "metros" => Distance(1.0),
        "km" => Distance(1000.0),
        "in" | "inch" | "inches" | "pulgada" | "pulgadas" => Distance(0.0254),
        "ft" | "foot" | "feet" | "pie" | "pies" => Distance(0.3048),
        "mi" | "mile" | "miles" | "milla" | "millas" => Distance(1609.344),
        "g" | "grams" | "gramos" => Mass(1.0),
        "kg" | "kilos" => Mass(1000.0),
        "lb" | "lbs" | "pounds" | "libras" => Mass(453.592_37),
        "oz" | "ounces" | "onzas" => Mass(28.349_523_125),
        "kb" => Data(1e3),
        "mb" => Data(1e6),
        "gb" => Data(1e9),
        "tb" => Data(1e12),
        "kib" => Data(1024.0),
        "mib" => Data(1_048_576.0),
        "gib" => Data(1_073_741_824.0),
        "tib" => Data(1_099_511_627_776.0),
        "s" | "second" | "seconds" | "segundo" | "segundos" => Time(1.0),
        "min" | "minute" | "minutes" | "minuto" | "minutos" => Time(60.0),
        "h" | "hour" | "hours" | "hora" | "horas" => Time(3600.0),
        "d" | "day" | "days" | "día" | "días" | "dia" | "dias" => Time(86400.0),
        "ml" => Volume(0.001),
        "l" | "liters" | "litros" => Volume(1.0),
        "gal" | "gallons" | "galones" => Volume(3.785_411_784),
        "km/h" => Speed(1.0 / 3.6),
        "m/s" => Speed(1.0),
        "mph" => Speed(0.447_04),
        "c" => Celsius,
        "f" => Fahrenheit,
        "k" => Kelvin,
        _ => return None,
    })
}

fn convert(v: f64, a: Unit, b: Unit) -> Option<f64> {
    use Unit::*;
    Some(match (a, b) {
        (Distance(x), Distance(y))
        | (Mass(x), Mass(y))
        | (Data(x), Data(y))
        | (Time(x), Time(y))
        | (Volume(x), Volume(y))
        | (Speed(x), Speed(y)) => v * x / y,
        (Celsius | Fahrenheit | Kelvin, Celsius | Fahrenheit | Kelvin) => {
            let c = match a {
                Fahrenheit => (v - 32.0) / 1.8,
                Kelvin => v - 273.15,
                _ => v,
            };
            match b {
                Fahrenheit => c * 1.8 + 32.0,
                Kelvin => c + 273.15,
                _ => c,
            }
        }
        _ => return None,
    })
}

fn conversion(t: &str, comma: bool) -> Option<String> {
    let (minus, t) = t.strip_prefix('-').map_or((1.0, t), |r| (-1.0, r));
    let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))?;
    let v = minus * number(&t[..end], comma)?;
    let rest = t[end..].trim();
    let (of, a) = [" to ", " a ", " en ", " in "].iter().find_map(|word| rest.split_once(word))?;
    let (ua, ub) = (unit(of.trim())?, unit(a.trim())?);
    let r = show(convert(v, ua, ub)?, comma)?;
    let name = match ub {
        Unit::Celsius => "°C",
        Unit::Fahrenheit => "°F",
        Unit::Kelvin => "K",
        _ => a.trim(),
    };
    Some(format!("{r} {name}"))
}

struct Parser<'a> {
    comma: bool,
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn eat(&mut self, b: u8) -> bool {
        let si = self.peek() == Some(b);
        self.i += usize::from(si);
        si
    }

    fn add(&mut self, n: u8) -> Option<f64> {
        let mut v = self.product(n)?;
        loop {
            if self.eat(b'+') {
                v += self.product(n)?;
            } else if self.eat(b'-') {
                v -= self.product(n)?;
            } else {
                return Some(v);
            }
        }
    }

    fn product(&mut self, n: u8) -> Option<f64> {
        let mut v = self.sign(n)?;
        loop {
            if self.eat(b'*') {
                v *= self.sign(n)?;
            } else if self.eat(b'/') {
                v /= self.sign(n)?;
            } else {
                return Some(v);
            }
        }
    }

    fn sign(&mut self, n: u8) -> Option<f64> {
        if n > MAX_DEPTH {
            return None;
        }
        if self.eat(b'-') { Some(-self.sign(n + 1)?) } else { self.exponent(n) }
    }

    fn exponent(&mut self, n: u8) -> Option<f64> {
        let base = self.piece(n)?;
        if self.eat(b'^') { Some(base.powf(self.sign(n + 1)?)) } else { Some(base) }
    }

    fn piece(&mut self, n: u8) -> Option<f64> {
        if self.eat(b'(') {
            let v = self.add(n + 1)?;
            return self.eat(b')').then_some(v);
        }
        let from = self.i;
        while matches!(self.peek(), Some(b'0'..=b'9' | b'.' | b',')) {
            self.i += 1;
        }
        number(std::str::from_utf8(&self.s[from..self.i]).ok()?, self.comma)
    }
}

fn sum(t: &str, comma: bool) -> Option<String> {
    let s: String = t
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            'x' | '×' => '*',
            '÷' => '/',
            c => c,
        })
        .collect();
    // A lone number is not a sum: it would get in the way of searching for "7zip".
    let is_sum = s.char_indices().any(|(i, c)| i > 0 && "+-*/^".contains(c));
    if !is_sum || !s.is_ascii() {
        return None;
    }
    let mut l = Parser { comma, s: s.as_bytes(), i: 0 };
    let v = l.add(0)?;
    if l.i == s.len() { show(v, comma) } else { None }
}

#[cfg(test)]
mod tests {
    use super::solve;

    #[test]
    fn sums() {
        for (q, english, spanish) in [
            ("2+3*4", "14", "14"),
            ("(2+3)*4", "20", "20"),
            ("2^3^2", "512", "512"),
            ("-2^2", "-4", "-4"),
            ("10/4", "2.5", "2,5"),
            ("3 x 4", "12", "12"),
            ("0.1+0.2", "0.3", "0,3"),
            ("1234567*1", "1,234,567", "1.234.567"),
            ("5-5", "0", "0"),
        ] {
            assert_eq!(solve(q, false).as_deref(), Some(english), "{q}");
            assert_eq!(solve(q, true).as_deref(), Some(spanish), "{q}");
        }
        assert_eq!(solve("1,000.5 + 1", false).as_deref(), Some("1,001.5"));
        assert_eq!(solve("1.000,5 + 1", true).as_deref(), Some("1.001,5"));
        assert_eq!(solve("1280 * 1,21", true).as_deref(), Some("1.548,8"));
    }

    #[test]
    fn what_it_shows_can_be_typed_back() {
        for (q, r) in [
            ("1.000*2", "2.000"),
            ("1.234.567*1", "1.234.567"),
            ("1.000 m a km", "1 km"),
            ("10% de 1.500", "150"),
            // A point that does not separate thousands is still a decimal one.
            ("0.125*2", "0,25"),
            ("10.5*2", "21"),
            ("1000.500*1", "1.000,5"),
        ] {
            assert_eq!(solve(q, true).as_deref(), Some(r), "{q}");
        }
        assert_eq!(solve("1.000*2", false).as_deref(), Some("2"));
        assert_eq!(solve("1.23.456*1", true), None);
    }

    #[test]
    fn percentages_and_units() {
        for (q, r) in [
            ("20% of 350", "70"),
            ("20% de 350", "70"),
            ("15 in to cm", "38.1 cm"),
            ("15 in in cm", "38.1 cm"),
            ("15 pulgadas a cm", "38.1 cm"),
            ("100 c to f", "212 °F"),
            ("-40 f a c", "-40 °C"),
            ("0 c to k", "273.15 K"),
            ("1 tb en gb", "1,000 gb"),
            ("1 tib to gb", "1,099.5116 gb"),
            ("100 km/h to mph", "62.1371 mph"),
            ("90 min to h", "1.5 h"),
            ("120 segundos a minutos", "2 minutos"),
            ("48 horas en dias", "2 dias"),
        ] {
            assert_eq!(solve(q, false).as_deref(), Some(r), "{q}");
        }
    }

    #[test]
    fn not_a_sum() {
        for q in ["", "firefox", "7zip", "42", "1/0", "2+", "(2+3", "15 kg to cm", "1..2+3", "2**3"] {
            assert_eq!(solve(q, false), None, "{q}");
        }
        assert_eq!(solve(&("(".repeat(150) + "1+1"), false), None);
        assert_eq!(solve(&("-".repeat(190) + "1"), false), None);
    }
}
