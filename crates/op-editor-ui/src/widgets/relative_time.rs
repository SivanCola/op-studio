//! "5m ago" labels, shared by every list that shows how old something is.

use op_i18n::{translate, Locale};

/// How long ago something happened, in its largest whole unit.
pub fn relative_time_label(locale: Locale, elapsed_secs: u64) -> String {
    let (key, count) = match elapsed_secs {
        0..60 => return translate(locale, "fileMenu.justNow").to_owned(),
        60..3_600 => ("fileMenu.minutesAgo", elapsed_secs / 60),
        3_600..86_400 => ("fileMenu.hoursAgo", elapsed_secs / 3_600),
        _ => ("fileMenu.daysAgo", elapsed_secs / 86_400),
    };
    translate(locale, key).replace("{{count}}", &count.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_whole_unit_is_used() {
        let label = |secs| relative_time_label(Locale::EnUs, secs);
        assert_eq!(label(59), "just now");
        assert_eq!(label(3_599), "59m ago");
        assert_eq!(label(86_399), "23h ago");
        assert_eq!(label(86_400 * 12), "12d ago");
    }
}
