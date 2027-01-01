//! What a source can tell the app: what items cost in a market, and what they're called.

use std::collections::BTreeMap;

/// An auction house, by its region, ruleset and faction, such as `us-pvp-horde`. For Blackwater, which both factions
/// share, the faction is `neutral`.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Market(String);

const REGIONS: [&str; 5] = ["us", "eu", "kr", "tw", "cn"];
const RULESETS: [&str; 5] = ["normal", "pvp", "roleplay", "roleplay-pvp", "hardcore"];
const FACTIONS: [&str; 3] = ["alliance", "horde", "neutral"];

impl Market {
    /// From a name like that, in capitals or not. Any other name doesn't say which market it is.
    pub fn named(name: &str) -> Option<Self> {
        let name = name.to_ascii_lowercase();
        let (region, rest) = name.split_once('-')?;
        let (ruleset, faction) = rest.rsplit_once('-')?;
        let known =
            REGIONS.contains(&region) && RULESETS.contains(&ruleset) && FACTIONS.contains(&faction);
        known.then_some(Self(name))
    }

    pub fn name(&self) -> &str {
        &self.0
    }
}

/// Where a price comes from
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Source {
    ForeverTrading = 1,
    Auctionator = 2,
    GoonbergTerminal = 3,
    Undermine = 4,
}

impl Source {
    pub const ALL: [Self; 4] = [
        Self::ForeverTrading,
        Self::Auctionator,
        Self::GoonbergTerminal,
        Self::Undermine,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ForeverTrading => "ForeverTrading",
            Self::Auctionator => "Auctionator",
            Self::GoonbergTerminal => "Goonberg Terminal",
            Self::Undermine => "Undermine",
        }
    }

    /// The ones whose names are in a list, such as "ForeverTrading, Auctionator"
    pub fn named_in(list: &str) -> Vec<Self> {
        let is_there = |source: &Self| list.split(", ").any(|name| name == source.name());
        Self::ALL.into_iter().filter(is_there).collect()
    }
}

/// Everything a source has, such as what's in an addon's file
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub markets: BTreeMap<Market, MarketReport>,
    /// Markets with prices whose names don't say which one they are. Only the names are here, not the prices.
    pub unknown: Vec<String>,
    /// What items are called, by their numbers
    pub names: BTreeMap<u32, String>,
    /// The items that the player watches there, in the order they were picked
    pub watched: Vec<u32>,
}

/// What a source says about one market
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarketReport {
    pub prices: Vec<Price>,
    pub doubts: Vec<Doubt>,
    pub levels: Vec<PriceLevels>,
    pub scans: Vec<Scan>,
}

/// What an item cost at some time
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Price {
    pub item: u32,
    /// In seconds since 1970, UTC
    pub time: i64,
    pub kind: Kind,
    /// In copper
    pub price: i64,
    /// How many were listed, if the source says. It can also be the most that were listed at once until then that day:
    /// `docs/data-sources.md` says when.
    pub quantity: Option<u32>,
}

/// What a price says about its time. The later ones say more.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Kind {
    /// It's the last one of a day by this computer's clock, and the source doesn't say when that was. In a report, the
    /// time is midnight UTC on that date. The storage gives it back with the time of that day's last scan in the
    /// report, or else with a guess. If the report also has this price with its time, only that one counts.
    Closing = 0,
    /// The source saw it then.
    Seen = 1,
    /// It's the source's one price for a whole day in UTC, such as Undermine's. The time can be any on that day, and
    /// the storage gives it back with the last one.
    Daily = 2,
}

/// A price that the source saw and doesn't believe, because it's too low. It doesn't say how low.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Doubt {
    pub item: u32,
    /// When it last looked, in seconds since 1970, UTC
    pub time: i64,
    /// When it first saw a price that low
    pub since: i64,
    /// How many are listed, if it says
    pub quantity: Option<u32>,
}

/// A look at a whole market
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scan {
    /// In seconds since 1970, UTC
    pub time: i64,
    /// If the source says it saw everything. An item that it didn't find wasn't for sale then.
    pub complete: bool,
}

/// What was listed of an item at some time, by price, the cheapest first
#[derive(Clone, Debug, PartialEq)]
pub struct PriceLevels {
    pub item: u32,
    /// In seconds since 1970, UTC
    pub time: i64,
    /// Each price in copper, the lowest first, and how many cost that. It's empty if nobody was selling the item.
    pub levels: Vec<(i64, u32)>,
}

/// The longest name of an item that the app takes. The game's own are shorter.
const LONGEST_NAME: usize = 100;

/// If a source's name for an item is one that the app can show. Its fonts can write every language of the game but
/// Korean and Chinese.
pub fn is_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= LONGEST_NAME && name.chars().all(is_letter)
}

/// If both of the app's fonts have a letter. These are the Latin and Cyrillic ones, and what's between words.
pub fn is_letter(letter: char) -> bool {
    matches!(letter,
        ' '..='~'
        | '\u{a0}'..='¬'
        | '®'..='ň'
        | 'Ŋ'..='ž'
        | 'Ѐ'..='џ'
        | '–' | '—' | '‘' | '’' | '‚' | '“' | '”' | '„' | '…')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_names_says_which_sources() {
        let names = Source::ALL.map(Source::name).join(", ");
        assert_eq!(Source::named_in(&names), Source::ALL);
        for source in Source::ALL {
            assert_eq!(Source::named_in(source.name()), [source]);
        }
        for names in ["", "Forever", "forevertrading", "Undermine,ForeverTrading"] {
            assert_eq!(Source::named_in(names), [], "{names}");
        }
    }

    #[test]
    fn an_items_name_is_one_that_the_app_can_show() {
        for name in [
            "Arcanite Bar",
            "Formula: Enchant 2H Weapon - Agility (Rank 3)",
            "Äußerst mächtige Öllampe",
            "Lingote de arcanita «mañana»",
            "Barre d’arcanite\u{a0}: cœur",
            "Lingotto di città",
            "Poção de coração",
            "Слиток арканита ёжика",
            &"a".repeat(LONGEST_NAME),
        ] {
            assert!(is_name(name), "{name}");
        }
        for name in [
            "",
            " ",
            "아케이나이트 주괴",
            "奥金锭",
            "Two\nlines",
            "Backwards \u{202e}rab",
            "Nothing\u{200b}there",
            &"a".repeat(LONGEST_NAME + 1),
        ] {
            assert!(!is_name(name), "{name}");
        }
    }

    #[test]
    fn a_market_has_one_name_however_it_is_written() {
        for (name, saved) in [
            ("us-pvp-Horde", "us-pvp-horde"),
            ("EU-normal-Alliance", "eu-normal-alliance"),
            ("kr-roleplay-pvp-Neutral", "kr-roleplay-pvp-neutral"),
        ] {
            let market = Market::named(name).unwrap();
            assert_eq!(market.name(), saved);
            assert_eq!(Market::named(saved), Some(market));
        }
    }

    #[test]
    fn a_name_that_does_not_say_which_market_it_is_is_not_one() {
        for name in [
            "",
            "-",
            "--",
            "?-Horde",
            "us-pvp",
            "us-pvp-?",
            "us-pvp-nil",
            "us-fresh-Horde",
            "xx-pvp-Horde",
            "us-pvp-Horde-",
            " us-pvp-Horde",
            "A Realm-Horde",
            "CAMWOW EU5 Realm 8 PvP-Horde",
        ] {
            assert_eq!(Market::named(name), None, "{name}");
        }
    }
}
