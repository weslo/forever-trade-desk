//! What an item has cost lately, so that today's price has something to be compared with. It's the app's own rule. The
//! reasons for it are under "The fair price" in `docs/plans/forever-trade-desk/REQUIREMENTS.md`.
//!
//! All of this goes by pairs of a day and what the item cost on it, in copper. A day comes once at most, and the oldest
//! comes first. Days are counted from 1970 in UTC. "Today" is the day of the item's newest price, whatever the
//! computer's clock says.

const WEEK: i64 = 7;

/// The fair price on a day: the middle one of the prices behind it. With only two, it's halfway between them, rounded
/// down to whole copper.
pub fn on(day: i64, days: &[(i64, i64)]) -> Option<i64> {
    let mut prices: Vec<_> = behind(day, days).iter().map(|(_, price)| *price).collect();
    prices.sort_unstable();
    match prices[..] {
        [] => None,
        [one] => Some(one),
        [low, high] => Some(low.midpoint(high)),
        [_, middle, ..] => Some(middle),
    }
}

/// The prices that a day's fair price comes from: the last 3 before that day, and none from over a week before it.
pub fn behind(day: i64, days: &[(i64, i64)]) -> &[(i64, i64)] {
    let before = |day| days.partition_point(|(other, _)| *other < day);
    let end = before(day);
    &days[before(day - WEEK).max(end.saturating_sub(3))..end]
}

/// The day a week before, and its fair price. If it had none, it's the closest day that had one, at most 3 days away. If
/// two are as close, it's the later one.
pub fn a_week_before(day: i64, days: &[(i64, i64)]) -> Option<(i64, i64)> {
    let closest = [0, 1, -1, 2, -2, 3, -3].map(|away| day - WEEK + away);
    closest
        .into_iter()
        .find_map(|day| Some((day, on(day, days)?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One price a day, from day 100 on. A 0 is a day without one.
    fn days(prices: &[i64]) -> Vec<(i64, i64)> {
        let days = (100..).zip(prices.iter().copied());
        days.filter(|(_, price)| *price > 0).collect()
    }

    /// The fair price on the last of these days
    fn today(prices: &[i64]) -> Option<i64> {
        let days = days(prices);
        on(days.last().unwrap().0, &days)
    }

    #[test]
    fn it_is_the_middle_one_of_the_last_three_days_before_today() {
        assert_eq!(today(&[900, 900, 20, 30, 10, 500]), Some(20));
        assert_eq!(today(&[1, 1, 10, 30, 20, 500]), Some(20));
        // Today's own price changes nothing
        assert_eq!(today(&[900, 900, 20, 30, 10, 1]), Some(20));
    }

    #[test]
    fn one_odd_day_does_not_decide() {
        for (odd, expected) in [(1, 100), (10_000, 102)] {
            for [a, b, c] in [[odd, 100, 102], [100, odd, 102], [100, 102, odd]] {
                assert_eq!(today(&[a, b, c, 101]), Some(expected));
            }
        }
    }

    #[test]
    fn a_new_item_has_one_from_its_second_day_on() {
        assert_eq!(on(100, &[]), None);
        assert_eq!(today(&[70]), None);
        assert_eq!(today(&[70, 500]), Some(70));
        // Halfway between two days, and never half a copper
        assert_eq!(today(&[70, 80, 500]), Some(75));
        assert_eq!(today(&[81, 70, 500]), Some(75));
        assert_eq!(today(&[70, 80, 90, 500]), Some(80));
    }

    #[test]
    fn missing_days_are_passed_over_for_up_to_a_week() {
        assert_eq!(today(&[10, 0, 0, 30, 0, 20, 500]), Some(20));
        // The 10 is from 7 days ago, and then from 8
        assert_eq!(today(&[10, 0, 0, 0, 0, 30, 20, 500]), Some(20));
        assert_eq!(today(&[10, 0, 0, 0, 0, 0, 30, 20, 500]), Some(25));
        // The 30 is, too
        assert_eq!(today(&[10, 20, 30, 0, 0, 0, 0, 0, 0, 500]), Some(30));
        assert_eq!(today(&[10, 20, 30, 0, 0, 0, 0, 0, 0, 0, 500]), None);
    }

    #[test]
    fn it_says_which_days_are_behind_it() {
        let days = days(&[10, 0, 30, 20, 0, 40]);
        assert_eq!(behind(105, &days), [(100, 10), (102, 30), (103, 20)]);
        assert_eq!(behind(106, &days), [(102, 30), (103, 20), (105, 40)]);
        assert_eq!(behind(110, &days), [(103, 20), (105, 40)]);
        assert_eq!(behind(100, &days), []);
        assert_eq!(behind(113, &days), []);
    }

    /// Today is day 120, so a week before is day 113. Its fair price comes from days 106 to 112.
    #[test]
    fn a_week_before_is_the_closest_day_that_had_one() {
        for (days, expected) in [
            (
                &[(105, 90), (106, 40), (112, 10), (113, 90)][..],
                Some((113, 25)),
            ),
            // The item was new then
            (&[(113, 10)], Some((114, 10))),
            (&[(115, 10)], Some((116, 10))),
            (&[(116, 10)], None),
            // Nobody had sold it for a while
            (&[(105, 10)], Some((112, 10))),
            (&[(103, 10)], Some((110, 10))),
            (&[(102, 10)], None),
            // Days 112 and 114 are as close
            (&[(105, 10), (113, 20)], Some((114, 20))),
        ] {
            assert_eq!(a_week_before(120, days), expected, "{days:?}");
        }
    }
}
