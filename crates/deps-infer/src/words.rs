//! A command line's words, as `shell_words::split` gives them.

pub use shell_words::ParseError;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;

type Kept = VecDeque<(Arc<str>, Arc<Vec<String>>)>;

thread_local!(static KEPT: RefCell<Kept> = Default::default());

/// The words of a command, keeping the answers each thread used last:
/// preparing one step asks for the same command up to a dozen times. The
/// thread that derives the step is handed them (`kept_here`, `keep_here`).
pub fn command_words(text: &str) -> Result<Arc<Vec<String>>, ParseError> {
    const KEEP: usize = 4;
    KEPT.with_borrow_mut(|kept| {
        let at = kept.iter().position(|(of, _)| **of == *text);
        let (of, words) = match at.and_then(|at| kept.remove(at)) {
            Some(known) => known,
            None => (text.into(), Arc::new(split(text)?)),
        };
        kept.truncate(KEEP - 1);
        kept.push_front((of, words.clone()));
        Ok(words)
    })
}

/// What `command_words` keeps on this thread, for another to begin with.
pub fn kept_here() -> Kept {
    KEPT.with_borrow(Clone::clone)
}

/// Begins with what another thread kept.
pub fn keep_here(kept: Kept) {
    KEPT.set(kept);
}

/// `shell_words::split`, which adds to a word one character at a time: this
/// copies each run between quotes and backslashes at once. Every step's command
/// is split several times, and a compile's runs to thousands of characters.
pub fn split(text: &str) -> Result<Vec<String>, ParseError> {
    let b = text.as_bytes();
    let blank = |c: u8| matches!(c, b' ' | b'\t' | b'\n');
    // Whether a byte ends a word or stands for something else in one.
    const ODD: [bool; 256] = {
        let mut odd = [false; 256];
        let mut of = b" \t\n'\"\\".as_slice();
        while let [c, rest @ ..] = of {
            odd[*c as usize] = true;
            of = rest;
        }
        odd
    };
    // A word of a compile is a flag and its value, seldom shorter.
    let mut words = Vec::with_capacity(b.len() / 16 + 1);
    let mut at = 0;
    loop {
        while at < b.len() && blank(b[at]) {
            at += 1;
        }
        match b.get(at) {
            None => return Ok(words),
            Some(b'#') => {
                at += memchr::memchr(b'\n', &b[at..]).unwrap_or(b.len() - at);
                continue;
            }
            // A continued line before a word starts none.
            Some(b'\\') if b.get(at + 1) == Some(&b'\n') => {
                at += 2;
                continue;
            }
            Some(_) => {}
        }
        let mut word = String::new();
        // `run..at` is read and not yet copied. It ends only at an ASCII byte,
        // so it never cuts a character.
        let mut run = at;
        loop {
            let plain = b[at..].iter().position(|c| ODD[usize::from(*c)]);
            at = plain.map_or(b.len(), |n| at + n);
            match b.get(at) {
                None | Some(b' ' | b'\t' | b'\n') => break,
                Some(b'\'') => {
                    word.push_str(&text[run..at]);
                    let len = memchr::memchr(b'\'', &b[at + 1..]).ok_or(ParseError)?;
                    word.push_str(&text[at + 1..at + 1 + len]);
                    at += len + 2;
                    run = at;
                }
                Some(b'"') => {
                    word.push_str(&text[run..at]);
                    at += 1;
                    run = at;
                    loop {
                        at += memchr::memchr2(b'"', b'\\', &b[at..]).ok_or(ParseError)?;
                        if b[at] == b'"' {
                            break;
                        }
                        match b.get(at + 1).ok_or(ParseError)? {
                            b'\n' => {
                                word.push_str(&text[run..at]);
                                run = at + 2;
                            }
                            b'$' | b'`' | b'"' | b'\\' => {
                                word.push_str(&text[run..at]);
                                run = at + 1;
                            }
                            // Any other backslash stands for itself.
                            _ => {}
                        }
                        at += 2;
                    }
                    word.push_str(&text[run..at]);
                    at += 1;
                    run = at;
                }
                Some(b'\\') => {
                    let escaped = b.get(at + 1);
                    // The last character of the text stands for itself.
                    if escaped.is_some() {
                        word.push_str(&text[run..at]);
                        run = at + 1 + usize::from(escaped == Some(&b'\n'));
                        at += 1;
                    }
                    at += 1;
                }
                Some(_) => unreachable!("a byte that is not odd"),
            }
        }
        word.push_str(&text[run..at]);
        words.push(word);
    }
}

#[cfg(test)]
mod tests {
    use super::split;

    fn same(text: &str) {
        assert_eq!(split(text), shell_words::split(text), "{text:?}");
    }

    #[test]
    fn words_are_the_librarys_words() {
        for text in [
            "",
            "  \t\n ",
            "gcc -O2 -Ia/b -c ../a.c -o a.o",
            r#"gcc -DX=\"a.h\" '-DY="b c"' "-DZ=\"d e\"" -c a.c"#,
            "a '' \"\" b",
            "a#b #c d\ne",
            "'unclosed",
            "\"unclosed",
            "\"ends in \\",
            "ends in \\",
            "\\\nafter \\\n word\\\nword",
            "\"in\\\nside\" \"\\$ \\` \\a \\é\"",
            "naïve\\é 'é' \"é\"é",
        ] {
            same(text);
        }
    }

    /// Every text of up to six characters over the ones the grammar turns on,
    /// with a letter and a two-byte character.
    #[test]
    fn every_short_text_gives_the_librarys_words() {
        const OVER: [char; 9] = [' ', '\n', '\'', '"', '\\', '#', '$', 'a', 'é'];
        let mut texts = vec![String::new()];
        for _ in 0..6 {
            let longer: Vec<String> = texts
                .iter()
                .flat_map(|t| OVER.map(|c| format!("{t}{c}")))
                .collect();
            longer.iter().for_each(|t| same(t));
            texts = longer;
        }
    }
}
