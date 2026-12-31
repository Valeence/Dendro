//! Finds the rule of a window. Names are compared by Windows itself, without regard to the
//! language of the desktop.

use windows_sys::Win32::Globalization::{
    CompareStringOrdinal, FindStringOrdinal, CSTR_EQUAL, FIND_FROMSTART,
};

fn equals(a: &[u16], b: &[u16]) -> bool {
    a == b
        || a.len() == b.len()
            && unsafe {
                CompareStringOrdinal(a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, 1)
            } == CSTR_EQUAL
}

pub fn contains(title: &[u16], part: &[u16]) -> bool {
    part.is_empty()
        || part.len() <= title.len()
            && unsafe {
                FindStringOrdinal(
                    FIND_FROMSTART,
                    title.as_ptr(),
                    title.len() as i32,
                    part.as_ptr(),
                    part.len() as i32,
                    1,
                )
            } >= 0
}

fn without_exe(name: &[u16]) -> &[u16] {
    const SUFFIX: [u16; 4] = [b'.' as u16, b'e' as u16, b'x' as u16, b'e' as u16];
    match name.len().checked_sub(SUFFIX.len()) {
        Some(at) if equals(&name[at..], &SUFFIX) => &name[..at],
        _ => name,
    }
}

pub fn same_exe(a: &[u16], b: &[u16]) -> bool {
    a.is_empty() == b.is_empty() && equals(without_exe(a), without_exe(b))
}

pub fn is_cs2(exe: &[u16]) -> bool {
    equals(exe, &"cs2.exe".encode_utf16().collect::<Vec<_>>())
}

/// The best rule among pairs of a program and a part of a title, either of which may be empty. Both
/// together come before a title alone, then a program alone; then the longest title, then the first.
pub fn best<'a>(
    exe: &[u16],
    title: &[u16],
    rules: impl Iterator<Item = (&'a [u16], &'a [u16])>,
) -> Option<usize> {
    let mut found = None;
    let mut highest = (0, 0);
    for (index, (program, part)) in rules.enumerate() {
        if !program.is_empty() && !same_exe(program, exe) {
            continue;
        }
        let rank = (
            i32::from(!program.is_empty()) + 2 * i32::from(!part.is_empty()),
            part.len(),
        );
        if rank > highest && contains(title, part) {
            found = Some(index);
            highest = rank;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn choose(exe: &str, title: &str, rules: &[(&str, &str)]) -> Option<usize> {
        let rules: Vec<_> = rules.iter().map(|(e, t)| (wide(e), wide(t))).collect();
        best(
            &wide(exe),
            &wide(title),
            rules.iter().map(|(e, t)| (e.as_slice(), t.as_slice())),
        )
    }

    #[test]
    fn programs_are_compared_without_case_or_extension() {
        assert!(same_exe(&wide("Cs2"), &wide("cs2.EXE")));
        assert!(same_exe(&wide("écran.EXE"), &wide("ÉCRAN")));
        assert!(!same_exe(&wide("cs2.exe.exe"), &wide("cs2.exe")));
        assert!(!same_exe(&wide("step.exe"), &wide("step2")));
        assert!(is_cs2(&wide("CS2.ExE")));
        assert!(!is_cs2(&wide("other-cs2.exe")));
    }

    #[test]
    fn titles_are_searched_as_windows_does() {
        assert!(contains(&wide("🎬 Épisode — Lecteur"), &wide("éPISODE")));
        assert!(!contains(&wide("Épisode"), &wide("Episode")));
        assert!(!contains(&wide("i"), &wide("ı")));
        assert!(contains(&[], &[]));
    }

    #[test]
    fn the_most_precise_rule_wins() {
        let rules = [
            ("chrome.exe", ""),
            ("", "film"),
            ("", "film du soir"),
            ("chrome", "soir"),
            ("CHROME.EXE", "soir"),
        ];
        assert_eq!(choose("Chrome", "Film du soir", &rules), Some(3));
        assert_eq!(choose("Chrome", "Film du jour", &rules), Some(1));
        assert_eq!(choose("Firefox", "Film du soir", &rules), Some(2));
        assert_eq!(choose("Chrome", "Autre", &rules), Some(0));
        assert_eq!(choose("Firefox", "Soir", &rules), None);
        assert_eq!(choose("Firefox", "", &[("", "")]), None);
    }
}
