//! Recording file names (FR-028).

/// A local date and time to the second (the app makes it from the clock and the time zone).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// `CapturaX YYYY-MM-DD HH-MM-SS.mp4`, with ` (2)`, ` (3)`… before the extension while `exists`
/// says the name is taken (FR-028).
pub fn file_name(now: LocalTime, exists: impl Fn(&str) -> bool) -> String {
    let LocalTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = now;
    let stem = format!("CapturaX {year:04}-{month:02}-{day:02} {hour:02}-{minute:02}-{second:02}");
    let mut name = format!("{stem}.mp4");
    let mut n = 2u32;
    while exists(&name) {
        name = format!("{stem} ({n}).mp4");
        n += 1;
    }
    name
}

/// Whether `name` is one [`file_name`] gives.
pub fn is_file_name(name: &str) -> bool {
    let Some((date, rest)) = name
        .strip_prefix("CapturaX ")
        .and_then(|rest| rest.strip_suffix(".mp4"))
        .and_then(|rest| rest.split_at_checked("YYYY-MM-DD HH-MM-SS".len()))
    else {
        return false;
    };
    let dated = date.bytes().zip(*b"0000-00-00 00-00-00").all(|(got, form)| match form {
        b'0' => got.is_ascii_digit(),
        _ => got == form,
    });
    let number = rest.strip_prefix(" (").and_then(|rest| rest.strip_suffix(')'));
    dated
        && match number {
            None => rest.is_empty(),
            Some(n) => n.bytes().all(|b| b.is_ascii_digit()) && n.parse::<u32>().is_ok_and(|n| n >= 2),
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: LocalTime = LocalTime {
        year: 2026,
        month: 12,
        day: 1,
        hour: 15,
        minute: 33,
        second: 8,
    };

    #[test]
    fn the_name_has_the_date_and_time() {
        assert_eq!(file_name(NOW, |_| false), "CapturaX 2026-12-01 15-33-08.mp4");
        let early = LocalTime {
            year: 2027,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
            second: 5,
        };
        assert_eq!(file_name(early, |_| false), "CapturaX 2027-01-02 03-04-05.mp4");
    }

    #[test]
    fn only_our_names_are_ours() {
        let taken = "CapturaX 2026-12-01 15-33-08.mp4";
        assert!(is_file_name(&file_name(NOW, |_| false)));
        assert!(is_file_name(&file_name(NOW, |name| name == taken)));
        for other in [
            "CapturaX 2026-12-01 15-33-08.png",
            "CapturaX 2026-12-01 15-33-08 (1).mp4",
            "CapturaX 2026-12-01 15-33-08 (+2).mp4",
            "CapturaX 2026-12-01 15-33-08 (2) edit.mp4",
            "CapturaX 2026-12-01 15-33-08 edit.mp4",
            "CapturaX 2026-12-01.mp4",
            "CapturaX 2026-12-01 15-33-0é.mp4",
            "Holiday.mp4",
        ] {
            assert!(!is_file_name(other), "{other}");
        }
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let taken = [
            "CapturaX 2026-12-01 15-33-08.mp4",
            "CapturaX 2026-12-01 15-33-08 (2).mp4",
        ];
        assert_eq!(
            file_name(NOW, |name| taken.contains(&name)),
            "CapturaX 2026-12-01 15-33-08 (3).mp4"
        );
        assert_eq!(
            file_name(NOW, |name| name == taken[0]),
            "CapturaX 2026-12-01 15-33-08 (2).mp4"
        );
    }
}
