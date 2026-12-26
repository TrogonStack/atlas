//! Which revision of a decision applied on a date. Works on stated dates only
//! and never fills a gap with a guess.

use crate::authored_date::AuthoredDate;

/// When a revision stopped applying for a reason other than the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// Nothing ended it.
    Open,
    /// It no longer applied from this day on.
    On(AuthoredDate),
    /// It ended, and nobody stated when.
    Undated,
}

/// One revision that was adopted. A proposal or a rejection never applied, so
/// it is not one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptedRevision {
    pub number: u64,
    pub decided_on: Option<AuthoredDate>,
    pub end: End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Applied {
    Revision(u64),
    /// The date is before the first decision, or after the last one ended.
    Nothing,
    /// These revisions have a missing or contradictory date that could change
    /// the answer.
    Unknown(Vec<u64>),
}

/// The revision in force on `date`. `revisions` is ordered by number. Each
/// one applies from its own date until the next one's, or until it ended.
///
/// A date earlier than that of a previous revision contradicts the order the
/// revisions were made in, so it counts as missing.
#[must_use]
pub fn applied_on(revisions: &[AdoptedRevision], date: &AuthoredDate) -> Applied {
    let mut latest: Option<&AuthoredDate> = None;
    let starts: Vec<Option<&AuthoredDate>> = revisions
        .iter()
        .map(|revision| {
            let start = revision.decided_on.as_ref()?;
            if latest.is_some_and(|latest| start < latest) {
                return None;
            }
            latest = Some(start);
            Some(start)
        })
        .collect();

    // A revision with no date of its own that ended by then had started too,
    // unless its end contradicts the revisions before it.
    let mut before: Option<&AuthoredDate> = None;
    let ended: Vec<bool> = revisions
        .iter()
        .zip(&starts)
        .map(|(revision, start)| {
            before = start.or(before);
            matches!(&revision.end, End::On(end)
                if start.is_none() && end <= date && before.is_none_or(|before| before <= end))
        })
        .collect();
    let started = starts
        .iter()
        .zip(&ended)
        .rposition(|(start, ended)| *ended || start.is_some_and(|start| start <= date));

    // Undated revisions between the last one known to have started and the
    // next one known not to have could have started by then.
    let after = started.map_or(0, |index| index + 1);
    let mut unclear: Vec<u64> = starts[after..]
        .iter()
        .zip(&revisions[after..])
        .take_while(|(start, _)| start.is_none())
        .map(|(_, revision)| revision.number)
        .collect();

    let last = started.map_or(Applied::Nothing, |index| {
        let revision = &revisions[index];
        match (&revision.end, starts[index]) {
            _ if ended[index] => Applied::Nothing,
            (End::Open, _) => Applied::Revision(revision.number),
            (End::On(end), Some(start)) if start <= end => {
                if date < end {
                    Applied::Revision(revision.number)
                } else {
                    Applied::Nothing
                }
            }
            (End::On(_) | End::Undated, _) => Applied::Unknown(vec![revision.number]),
        }
    });
    if unclear.is_empty() {
        return last;
    }
    // Were none of them decided by then, the last one's own end would matter.
    if let Applied::Unknown(numbers) = last {
        unclear.splice(0..0, numbers);
    }
    Applied::Unknown(unclear)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn day(value: &str) -> AuthoredDate {
        value.parse().unwrap()
    }

    fn history(dates: &[Option<&str>]) -> Vec<AdoptedRevision> {
        dates
            .iter()
            .zip(1..)
            .map(|(date, number)| AdoptedRevision {
                number,
                decided_on: date.map(day),
                end: End::Open,
            })
            .collect()
    }

    fn on(revisions: &[AdoptedRevision], date: &str) -> Applied {
        applied_on(revisions, &day(date))
    }

    #[test]
    fn a_revision_applies_from_its_day_until_the_next_one() {
        let revisions = history(&[Some("2020-01-10"), Some("2022-05-01")]);
        assert_eq!(on(&revisions, "2020-01-09"), Applied::Nothing);
        assert_eq!(on(&revisions, "2020-01-10"), Applied::Revision(1));
        assert_eq!(on(&revisions, "2022-04-30"), Applied::Revision(1));
        assert_eq!(on(&revisions, "2022-05-01"), Applied::Revision(2));
        assert_eq!(on(&revisions, "2030-01-01"), Applied::Revision(2));
        assert_eq!(on(&[], "2030-01-01"), Applied::Nothing);
    }

    #[test]
    fn two_revisions_on_one_day_leave_the_later_one() {
        let revisions = history(&[Some("2020-01-10"), Some("2020-01-10")]);
        assert_eq!(on(&revisions, "2020-01-10"), Applied::Revision(2));
    }

    #[test]
    fn a_missing_date_matters_only_where_it_could_change_the_answer() {
        let revisions = history(&[Some("2020-01-01"), None, Some("2022-01-01")]);
        assert_eq!(on(&revisions, "2019-12-31"), Applied::Nothing);
        assert_eq!(on(&revisions, "2021-01-01"), Applied::Unknown(vec![2]));
        assert_eq!(on(&revisions, "2022-01-01"), Applied::Revision(3));

        let first = history(&[None, Some("2022-01-01")]);
        assert_eq!(on(&first, "2021-01-01"), Applied::Unknown(vec![1]));
        assert_eq!(on(&first, "2022-01-01"), Applied::Revision(2));

        let last = history(&[Some("2020-01-01"), None, None]);
        assert_eq!(on(&last, "2019-01-01"), Applied::Nothing);
        assert_eq!(on(&last, "2021-01-01"), Applied::Unknown(vec![2, 3]));
    }

    #[test]
    fn a_date_that_goes_backwards_counts_as_missing() {
        let revisions = history(&[Some("2022-01-01"), Some("2020-01-01"), Some("2023-01-01")]);
        assert_eq!(on(&revisions, "2021-01-01"), Applied::Nothing);
        assert_eq!(on(&revisions, "2022-06-01"), Applied::Unknown(vec![2]));
        assert_eq!(on(&revisions, "2023-01-01"), Applied::Revision(3));
    }

    #[test]
    fn a_revision_that_ended_applies_only_until_that_day() {
        let mut revisions = history(&[Some("2020-01-01")]);
        revisions[0].end = End::On(day("2021-01-01"));
        assert_eq!(on(&revisions, "2020-12-31"), Applied::Revision(1));
        assert_eq!(on(&revisions, "2021-01-01"), Applied::Nothing);

        revisions[0].end = End::Undated;
        assert_eq!(on(&revisions, "2019-01-01"), Applied::Nothing);
        assert_eq!(on(&revisions, "2020-12-31"), Applied::Unknown(vec![1]));

        revisions[0].end = End::On(day("2019-01-01"));
        assert_eq!(on(&revisions, "2020-12-31"), Applied::Unknown(vec![1]));
    }

    #[test]
    fn an_undated_revision_that_ended_had_started_by_then() {
        let mut lone = history(&[None]);
        lone[0].end = End::On(day("2021-01-01"));
        assert_eq!(on(&lone, "2020-06-01"), Applied::Unknown(vec![1]));
        assert_eq!(on(&lone, "2021-01-01"), Applied::Nothing);

        // It took over from revision 1 before it ended.
        let mut second = history(&[Some("2020-01-01"), None]);
        second[1].end = End::On(day("2021-01-01"));
        assert_eq!(on(&second, "2020-06-01"), Applied::Unknown(vec![2]));
        assert_eq!(on(&second, "2022-01-01"), Applied::Nothing);

        // An end before the revision it follows contradicts the order.
        second[1].end = End::On(day("2019-01-01"));
        assert_eq!(on(&second, "2022-01-01"), Applied::Unknown(vec![2]));
    }

    #[test]
    fn an_unknown_names_every_revision_that_could_settle_it() {
        let mut revisions = history(&[Some("2020-01-01"), None]);
        revisions[0].end = End::Undated;
        // Revision 2 may have started later, and then the end of 1 matters.
        assert_eq!(on(&revisions, "2021-01-01"), Applied::Unknown(vec![1, 2]));
        revisions[0].end = End::On(day("2020-06-01"));
        assert_eq!(on(&revisions, "2021-01-01"), Applied::Unknown(vec![2]));
    }

    #[test]
    fn a_gap_between_an_end_and_the_next_revision_is_a_gap() {
        let mut revisions = history(&[Some("2020-01-01"), Some("2022-01-01")]);
        revisions[0].end = End::On(day("2021-01-01"));
        assert_eq!(on(&revisions, "2021-06-01"), Applied::Nothing);
        assert_eq!(on(&revisions, "2022-06-01"), Applied::Revision(2));
    }
}
