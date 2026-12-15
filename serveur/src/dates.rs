//! Dates « AAAA-MM-JJ » sans fuseau : le jour d'aujourd'hui est donné par l'appareil.

/// Nombre de jours depuis le 01/01/1970 (calendrier grégorien).
pub fn parse(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    let y: i64 = s[0..4].parse().ok()?;
    let m: i64 = s[5..7].parse().ok()?;
    let d: i64 = s[8..10].parse().ok()?;
    if !(2000..=2100).contains(&y) || !(1..=12).contains(&m) || d < 1 || d > days_in(y, m) {
        return None;
    }
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

fn days_in(y: i64, m: i64) -> i64 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

pub fn fmt(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aller_retour() {
        assert_eq!(parse("1970-01-01"), None); // avant 2000 : refusé
        assert_eq!(parse("2000-03-01").map(fmt).as_deref(), Some("2000-03-01"));
        let a = parse("2026-12-15").unwrap();
        assert_eq!(fmt(a + 17), "2027-01-01");
        assert_eq!(parse("2028-02-29").map(fmt).as_deref(), Some("2028-02-29"));
        assert_eq!(parse("2028-03-01").unwrap() - parse("2028-02-28").unwrap(), 2);
    }
    #[test]
    fn refus() {
        for s in ["", "2026-2-3", "2026-13-01", "2026-02-30", "2027-02-29", "20261215", "2026-12-15T", "abcd-ef-gh", "2026/12/15"] {
            assert!(parse(s).is_none(), "{s}");
        }
    }
}
