//! How the app writes numbers and names on screen.

use std::collections::BTreeSet;

use crate::market::{Market, Source};

/// The true minus sign
const MINUS: char = '\u{2212}';

/// A price, such as "35g 00s", "155g" or "87s 40c"
pub fn money(price: i64) -> String {
    let (gold, silver, copper) = (price / 10_000, price / 100 % 100, price % 100);
    match gold {
        0 => format!("{silver}s {copper:02}c"),
        1..100 => format!("{gold}g {silver:02}s"),
        _ => format!("{}g", count(gold)),
    }
}

/// Such as "2,905"
pub fn count(number: impl Into<i64>) -> String {
    let number = number.into().to_string();
    let mut text = String::new();
    for (n, digit) in number.char_indices() {
        if n > 0 && (number.len() - n).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// A quantity that's usual, with only its first two digits, such as "3,600"
pub fn about(number: u32) -> String {
    let number = i64::from(number);
    let digits = number.checked_ilog10().unwrap_or_default();
    let unit = 10_i64.pow(digits.saturating_sub(1));
    count((number + unit / 2) / unit * unit)
}

/// How far a number is from another one, such as "+4%"
pub fn change(percent: i64) -> String {
    match percent {
        0 => "0%".into(),
        1.. => format!("+{}%", count(percent)),
        _ => format!("{MINUS}{}%", count(-percent)),
    }
}

/// The same in words, such as "20% below fair"
pub fn compared(percent: i64, what: &str) -> String {
    let side = match percent {
        0 => return format!("Same as {what}"),
        1.. => "above",
        _ => "below",
    };
    format!("{}% {side} {what}", count(percent.abs()))
}

/// How many times as many, from tenths, such as "3.2×"
pub fn times(tenths: i64) -> String {
    format!("{}.{}×", count(tenths / 10), tenths % 10)
}

/// A limit in tenths, such as "3×"
pub fn limit(tenths: i64) -> String {
    format!("{}×", self::tenths(tenths))
}

/// Tenths as a number, such as "2.5" or "3"
pub fn tenths(tenths: i64) -> String {
    match (count(tenths / 10), tenths % 10) {
        (whole, 0) => whole,
        (whole, rest) => format!("{whole}.{rest}"),
    }
}

/// How big a file is, such as "0.4 MB" or "12 MB"
pub fn size(bytes: u64) -> String {
    // No file is "0 MB"
    let tenths = (bytes * 10).div_ceil(1 << 20) as i64;
    let size = if tenths < 100 {
        self::tenths(tenths)
    } else {
        count((tenths + 5) / 10)
    };
    format!("{size} MB")
}

/// How many of something, such as "1 day" or "7,412 prices"
pub fn number_of(number: i64, what: &str) -> String {
    let s = if number == 1 { "" } else { "s" };
    format!("{} {what}{s}", count(number))
}

/// What a market is called, such as "EU Normal, Alliance"
pub fn market(market: &Market) -> String {
    let (realm, faction) = market.name().rsplit_once('-').unwrap_or_default();
    let words = realm.split('-').map(|word| match word {
        "us" | "eu" | "kr" | "tw" | "cn" => word.to_uppercase(),
        "pvp" => "PvP".into(),
        _ => capital(word),
    });
    let words: Vec<_> = words.collect();
    let faction = match faction {
        "neutral" => "Blackwater".into(),
        _ => capital(faction),
    };
    format!("{}, {faction}", words.join(" "))
}

/// Such as "Undermine and ForeverTrading"
pub fn sources(sources: impl Iterator<Item = Source>) -> String {
    let sources: BTreeSet<_> = sources.collect();
    let mut names: Vec<_> = sources.into_iter().rev().map(Source::name).collect();
    match names.pop() {
        Some(last) if !names.is_empty() => format!("{} and {last}", names.join(", ")),
        last => last.unwrap_or_default().into(),
    }
}

fn capital(word: &str) -> String {
    let (first, rest) = word.split_at(1.min(word.len()));
    first.to_uppercase() + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_price_is_in_gold_and_silver() {
        for (price, text) in [
            (1, "0s 01c"),
            (840, "8s 40c"),
            (9_999, "99s 99c"),
            (10_000, "1g 00s"),
            (15_399, "1g 53s"),
            (999_999, "99g 99s"),
            (1_000_000, "100g"),
            (12_345_678, "1,234g"),
        ] {
            assert_eq!(money(price), text);
        }
    }

    #[test]
    fn a_number_has_its_commas_and_its_sign() {
        for (number, text) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1,000"),
            (100_000, "100,000"),
            (1_234_567, "1,234,567"),
        ] {
            assert_eq!(count(number), text);
        }
        for (percent, text, words) in [
            (0, "0%", "Same as fair"),
            (4, "+4%", "4% above fair"),
            (-20, "\u{2212}20%", "20% below fair"),
            (1500, "+1,500%", "1,500% above fair"),
        ] {
            assert_eq!(change(percent), text);
            assert_eq!(compared(percent, "fair"), words);
        }
        assert_eq!([times(0), times(32), times(30)], ["0.0×", "3.2×", "3.0×"]);
        assert_eq!([limit(30), limit(35), limit(100)], ["3×", "3.5×", "10×"]);
        assert_eq!(
            [tenths(0), tenths(25), tenths(10_000)],
            ["0", "2.5", "1,000"]
        );
        assert_eq!(
            [number_of(1, "day"), number_of(7, "day")],
            ["1 day", "7 days"]
        );
    }

    #[test]
    fn a_usual_quantity_is_about_right() {
        for (number, text) in [
            (0, "0"),
            (7, "7"),
            (37, "37"),
            (344, "340"),
            (345, "350"),
            (3_612, "3,600"),
            (9_960, "10,000"),
            (u32::MAX, "4,300,000,000"),
        ] {
            assert_eq!(about(number), text);
        }
    }

    #[test]
    fn a_file_is_as_big_as_people_say() {
        const MB: u64 = 1 << 20;
        for (bytes, text) in [
            (1, "0.1 MB"),
            (MB / 10, "0.1 MB"),
            (MB * 4 / 10 + 1, "0.5 MB"),
            (MB, "1 MB"),
            (MB * 64 / 10, "6.4 MB"),
            (MB * 99 / 10, "9.9 MB"),
            (MB * 10, "10 MB"),
            (MB * 124 / 10, "12 MB"),
            (MB * 125 / 10, "13 MB"),
            (MB * 1_234, "1,234 MB"),
        ] {
            assert_eq!(size(bytes), text);
        }
    }

    #[test]
    fn a_list_of_sources_names_each_one_once() {
        let (undermine, addon) = (Source::Undermine, Source::ForeverTrading);
        for (from, text) in [
            (&[] as &[_], ""),
            (&[addon, addon], "ForeverTrading"),
            (&[addon, undermine, addon], "Undermine and ForeverTrading"),
            (
                &Source::ALL,
                "Undermine, Goonberg Terminal, Auctionator and ForeverTrading",
            ),
        ] {
            assert_eq!(sources(from.iter().copied()), text);
        }
    }

    #[test]
    fn a_market_has_a_name_people_know() {
        for (name, text) in [
            ("eu-normal-alliance", "EU Normal, Alliance"),
            ("us-pvp-horde", "US PvP, Horde"),
            ("kr-roleplay-pvp-neutral", "KR Roleplay PvP, Blackwater"),
            ("tw-hardcore-horde", "TW Hardcore, Horde"),
        ] {
            assert_eq!(market(&Market::named(name).unwrap()), text);
        }
    }
}
