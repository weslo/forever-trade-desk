//! Finds items by their name or their number, while the user types it.

use crate::storage::{Error, Storage};

/// How many items it finds at most
pub const MOST: usize = 8;

/// The items that fit a text, the best ones first. After one that fits exactly come the ones in `first`, which are the
/// ones the user most likely means. If several are as good, they're in that order too, or else in the alphabet's.
pub fn find(storage: &Storage, text: &str, first: &[u32]) -> Result<Vec<u32>, Error> {
    let text = plain(text);
    if text.is_empty() {
        return Ok(vec![]);
    }
    let start_of_a_word = format!(" {text}");
    // An item without a name is called "Item 12345" on screen
    let number = text.strip_prefix("item ").unwrap_or(&text);
    let names = storage.names()?;
    let fitting = names.iter().filter_map(|(item, name)| {
        let (name, digits) = (plain(name), item.to_string());
        let fits = [
            digits == number || name == text,
            name.starts_with(&text),
            name.contains(&start_of_a_word),
            name.contains(&text),
        ];
        let (best, name) = match fits.iter().position(|fits| *fits) {
            Some(best) => (best, name),
            // The user may still be typing its number, so these go by that
            None if digits.starts_with(number) => (fits.len(), String::new()),
            None => return None,
        };
        let place = first.iter().position(|other| other == item);
        Some((best > 0, place.is_none(), best, place, name, *item))
    });
    let mut found: Vec<_> = fitting.collect();
    found.sort_unstable();
    let mut found: Vec<_> = found.into_iter().map(|(.., item)| item).collect();
    if let Ok(item) = number.parse()
        && !names.contains_key(&item)
        && storage.knows(item)?
    {
        found.insert(0, item);
    }
    found.truncate(MOST);
    Ok(found)
}

/// A text the way it's compared. Capitals and apostrophes make no difference.
fn plain(text: &str) -> String {
    let letters = text
        .trim()
        .chars()
        .filter(|letter| !matches!(letter, '\'' | '’'));
    letters.flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::{Kind, Market, MarketReport, Price, Report, Source};
    use crate::storage::List;
    use crate::test_folder::Folder;

    /// Saved data with these names, and a price of an item without one
    fn storage(folder: &Folder, names: &[(u32, &str)], without_a_name: u32) -> Storage {
        let price = Price {
            item: without_a_name,
            time: 1_800_000_000,
            kind: Kind::Seen,
            price: 100,
            quantity: None,
        };
        let prices = MarketReport {
            prices: vec![price],
            ..MarketReport::default()
        };
        let names = names.iter().map(|(item, name)| (*item, (*name).into()));
        let report = Report {
            markets: [(Market::named("tw-pvp-horde").unwrap(), prices)].into(),
            names: names.collect(),
            ..Report::default()
        };
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.add(Source::ForeverTrading, report).unwrap();
        storage
    }

    #[test]
    fn the_best_ones_come_first() {
        let folder = Folder::new("search-order");
        let names = [
            (1, "Silver Bar"),
            (2, "Barbed Hook"),
            (3, "Crowbar"),
            (4, "Gold Bar"),
            (5, "Rod"),
            (6, "Bar"),
            (7, "Gold Bar"),
            (8, "Plans: Bar 1"),
        ];
        let storage = storage(&folder, &names, 900);
        let find_after = |first: &[u32], text: &str| find(&storage, text, first).unwrap();
        // The whole name, the start of it, the start of another word, and then anything else. Three are built in.
        let find = |text: &str| find_after(&[], text);
        assert_eq!(find("bar"), [6, 2, 12_360, 11_371, 4, 7, 251_291, 8]);
        assert_eq!(find("gold bar"), [4, 7]);
        assert_eq!(find("wbar"), [3]);
        assert_eq!(find("rba"), []);

        // The ones on the dashboard come right after the one that's called that, and in the dashboard's order
        let first = [1, 5, 3, 7, 2];
        assert_eq!(
            find_after(&first, "bar"),
            [6, 2, 1, 7, 3, 12_360, 11_371, 4]
        );
        assert_eq!(find_after(&first, "gold"), [7, 4]);
        assert_eq!(find_after(&first, "rod"), [5]);
    }

    #[test]
    fn capitals_and_apostrophes_make_no_difference() {
        let folder = Folder::new("search-letters");
        let names = [
            (1, "Wizard's Oil"),
            (2, "Un’Goro Soil"),
            (3, "Чёрный лотос"),
            (4, "Élixir"),
        ];
        let storage = storage(&folder, &names, 900);
        for (text, item) in [
            ("WIZARDS", 1),
            ("  wizard’s oil ", 1),
            ("ungoro", 2),
            ("un'g", 2),
            ("ЧЁРНЫЙ", 3),
            ("ЛОТ", 3),
            ("éLIX", 4),
        ] {
            assert_eq!(find(&storage, text, &[]).unwrap(), [item], "{text}");
        }
        for text in ["", "  ", "'", "%", "_", "wizards  oil"] {
            assert_eq!(find(&storage, text, &[]).unwrap(), [], "{text}");
        }
    }

    #[test]
    fn a_number_finds_its_item_with_or_without_a_name() {
        let folder = Folder::new("search-numbers");
        let names = [
            (274, "Rod 27"),
            (27, "Hook"),
            (2741, "Axe"),
            (2740, "Bow"),
            (5, "Item 90"),
        ];
        let storage = storage(&folder, &names, 901);
        let find = |text: &str| find(&storage, text, &[]).unwrap();
        assert_eq!(find("27"), [27, 274, 2740, 2741, 274_030, 274_274, 274_275]);
        assert_eq!(find("2741"), [2741]);
        assert_eq!(
            find("item 274"),
            [274, 2740, 2741, 274_030, 274_274, 274_275]
        );
        // No addon has named this one, but there's a price. Nobody knows the others.
        assert_eq!(find("901"), [901]);
        assert_eq!(find("Item 901"), [901]);
        assert_eq!(find("90"), [5]);
        // "741" is only the end of a number
        for text in ["902", "741", "99999999999999", "-901"] {
            assert_eq!(find(text), [], "{text}");
        }
        // One that's on a list can always be found
        for (item, list) in [(903, List::Watchlist), (904, List::Hidden)] {
            storage.put_on(list, item).unwrap();
            assert_eq!(find(&item.to_string()), [item]);
        }
    }
}
