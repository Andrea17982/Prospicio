//! Date civili in UTC, senza dipendenze. Algoritmo di Howard Hinnant.

use std::time::{SystemTime, UNIX_EPOCH};

pub const DAY: i64 = 86_400;

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn civil(ts: i64) -> (i64, u32, u32) {
    let z = ts.div_euclid(DAY) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub fn timestamp(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from(if m > 2 { m - 3 } else { m + 9 });
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) * DAY
}

fn month_len(y: i64, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Aggiunge mesi interi. Se il giorno non esiste nel mese d'arrivo usa l'ultimo del mese.
pub fn add_months(ts: i64, months: u32) -> i64 {
    let (y, m, d) = civil(ts);
    let total = i64::from(m - 1) + i64::from(months);
    let (y, m) = (y + total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    timestamp(y, m, d.min(month_len(y, m))) + ts.rem_euclid(DAY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for ts in [0, 951_782_400, 1_798_000_000, -86_400] {
            let (y, m, d) = civil(ts);
            assert_eq!(timestamp(y, m, d), ts.div_euclid(DAY) * DAY);
        }
        assert_eq!(civil(timestamp(2026, 12, 22)), (2026, 12, 22));
    }

    #[test]
    fn month_end_and_leap_years() {
        let next = |y, m, d, n| civil(add_months(timestamp(y, m, d), n));
        assert_eq!(next(2027, 1, 31, 1), (2027, 2, 28));
        assert_eq!(next(2028, 1, 31, 1), (2028, 2, 29));
        assert_eq!(next(2100, 1, 30, 1), (2100, 2, 28));
        assert_eq!(next(2026, 12, 22, 1), (2027, 1, 22));
        assert_eq!(next(2026, 11, 30, 3), (2027, 2, 28));
    }
}
