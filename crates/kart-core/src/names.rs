//! Sammenligning av skrevne svar med navn.

use crate::pack::Names;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    Exact,
    /// Én skrivefeil i et langt navn.
    Almost,
    No,
}

/// Gjør et navn sammenlignbart: små bokstaver, uten mellomrom og tegnsetting,
/// og uten aksenter. Æ, ø og å beholdes, fordi de er egne bokstaver på norsk.
pub fn normalize(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            'æ' | 'ø' | 'å' => Some(c),
            'á' | 'à' | 'â' | 'ä' | 'ã' => Some('a'),
            'é' | 'è' | 'ê' | 'ë' => Some('e'),
            'í' | 'ì' | 'î' | 'ï' => Some('i'),
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => Some('o'),
            'ú' | 'ù' | 'û' | 'ü' => Some('u'),
            'č' | 'ç' => Some('c'),
            'š' => Some('s'),
            'ž' => Some('z'),
            'đ' => Some('d'),
            'ŧ' => Some('t'),
            'ŋ' | 'ñ' => Some('n'),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}

/// Om `answer` er et av navnene. `strict` slår av toleransen for skrivefeil.
pub fn matches(answer: &str, names: &Names, strict: bool) -> Match {
    let answer = normalize(answer);
    if answer.is_empty() {
        return Match::No;
    }
    let mut best = Match::No;
    // Offisielle navn kan være flerspråklige: «Oslo - Oslove».
    let candidates = [names.nb.as_str(), names.en.as_str()]
        .into_iter()
        .chain(names.alt.iter().map(String::as_str))
        .flat_map(|name| core::iter::once(name).chain(name.split(" - ")));
    for candidate in candidates {
        let candidate = normalize(candidate);
        if candidate == answer {
            return Match::Exact;
        }
        if !strict
            && candidate.chars().count() >= 6
            // «Aurland 1» er et annet kraftverk enn «Aurland 3».
            && digits(&answer).eq(digits(&candidate))
            && edit_distance(&answer, &candidate) <= 1
        {
            best = Match::Almost;
        }
    }
    best
}

fn digits(text: &str) -> impl Iterator<Item = char> {
    text.chars().filter(char::is_ascii_digit)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let current = row[j + 1];
            row[j + 1] = (previous + usize::from(ca != cb))
                .min(row[j] + 1)
                .min(current + 1);
            previous = current;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(nb: &str, alt: &[&str]) -> Names {
        Names {
            nb: nb.into(),
            en: nb.into(),
            alt: alt.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn case_spacing_and_accents_do_not_matter() {
        let names = names("Bosnia-Hercegovina", &[]);
        assert_eq!(matches("bosnia hercegovina", &names, true), Match::Exact);
        assert_eq!(
            matches("Kárášjohka", &self::names("Karasjohka", &[]), true),
            Match::Exact
        );
    }

    #[test]
    fn norwegian_letters_are_their_own() {
        assert_eq!(matches("Alesund", &names("Ålesund", &[]), true), Match::No);
        assert_eq!(matches("Bodo", &names("Bodø", &[]), false), Match::No);
    }

    #[test]
    fn alternatives_and_multilingual_names_count() {
        assert_eq!(
            matches("UK", &names("Storbritannia", &["UK"]), true),
            Match::Exact
        );
        assert_eq!(
            matches("Oslove", &names("Oslo - Oslove", &[]), true),
            Match::Exact
        );
        assert_eq!(
            matches("Oslo", &names("Oslo - Oslove", &[]), true),
            Match::Exact
        );
    }

    #[test]
    fn a_wrong_number_is_no_typo() {
        let names = names("Aurland 3", &[]);
        assert_eq!(matches("Aurland 1", &names, false), Match::No);
        assert_eq!(matches("Aurland", &names, false), Match::No);
        assert_eq!(matches("Aurlnd 3", &names, false), Match::Almost);
    }

    #[test]
    fn one_typo_in_a_long_name_is_almost() {
        let names = names("Liechtenstein", &[]);
        assert_eq!(matches("Lichtenstein", &names, false), Match::Almost);
        assert_eq!(matches("Lichtenstein", &names, true), Match::No);
        assert_eq!(
            matches("Malt", &self::names("Malta", &[]), false),
            Match::No
        );
    }
}
