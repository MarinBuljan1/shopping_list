use js_sys::Date;
use serde::{Deserialize, Serialize};

const MONTH_NAMES: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct DateValue(i32);

impl DateValue {
    pub fn from_ymd(year: i32, month: u32, day: u32) -> Self {
        Self(days_from_civil(year, month, day))
    }

    pub fn today() -> Self {
        let now = Date::new_0();
        Self::from_ymd(
            now.get_full_year() as i32,
            now.get_month() + 1,
            now.get_date(),
        )
    }

    pub fn add_days(self, days: i32) -> Self {
        Self(self.0 + days)
    }

    pub fn days_since(self, other: Self) -> i32 {
        self.0 - other.0
    }

    pub fn format(self) -> String {
        let (year, month, day) = civil_from_days(self.0);
        format!("{day} {} {year}", MONTH_NAMES[month as usize - 1])
    }
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i32 {
    let adjusted_year = year - i32::from(month <= 2);
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let year_of_era = adjusted_year - era * 400;
    let shifted_month = month as i32 + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day as i32 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i32) -> (i32, u32, u32) {
    let shifted_days = days + 719_468;
    let era = if shifted_days >= 0 {
        shifted_days
    } else {
        shifted_days - 146_096
    } / 146_097;
    let day_of_era = shifted_days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i32::from(month <= 2);
    (year, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_known_dates_to_and_from_epoch_days() {
        let dates = [(1970, 1, 1), (2000, 2, 29), (2026, 8, 19), (2030, 12, 31)];

        for (year, month, day) in dates {
            let value = DateValue::from_ymd(year, month, day);
            assert_eq!(civil_from_days(value.0), (year, month, day));
        }
    }

    #[test]
    fn adds_days_across_month_and_year_boundaries() {
        let start = DateValue::from_ymd(2024, 2, 28);
        assert_eq!(civil_from_days(start.add_days(1).0), (2024, 2, 29));
        assert_eq!(civil_from_days(start.add_days(2).0), (2024, 3, 1));
        assert_eq!(
            civil_from_days(DateValue::from_ymd(2025, 12, 31).add_days(1).0),
            (2026, 1, 1)
        );
    }
}
