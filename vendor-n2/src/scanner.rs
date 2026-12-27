//! Scans an input string (source file) character by character.

use std::{io::Read, path::Path};

#[derive(Debug)]
pub struct ParseError {
    msg: String,
    ofs: usize,
}
pub type ParseResult<T> = Result<T, ParseError>;

pub struct Scanner<'a> {
    buf: &'a [u8],
    pub ofs: usize,
    pub line: usize,
}

impl<'a> Scanner<'a> {
    /// `text` ends in a nul, as `read_file_with_nul` leaves it.
    pub fn new(text: &'a str) -> Self {
        if !text.ends_with('\0') {
            panic!("Scanner requires nul-terminated buf");
        }
        Scanner {
            buf: text.as_bytes(),
            ofs: 0,
            line: 1,
        }
    }

    pub fn slice(&self, start: usize, end: usize) -> &'a str {
        // SAFETY: `new` takes a `str`, and every caller cuts it beside
        // an ASCII byte the scanner stopped at, never inside a character.
        unsafe { std::str::from_utf8_unchecked(&self.buf[start..end]) }
    }

    /// Assert the current position points at a \r\n pair.
    /// Used to skip over \r\n pairs in the input.
    #[cfg(feature = "crlf")]
    #[track_caller]
    fn assert_crlf(&self) {
        assert!(self.ofs < self.buf.len() - 2);
        assert!(self.buf[self.ofs] == b'\r');
        assert!(self.buf[self.ofs + 1] == b'\n');
    }

    fn get(&self) -> char {
        self.buf[self.ofs] as char
    }

    pub fn peek(&self) -> char {
        let c = self.get();
        #[cfg(feature = "crlf")]
        if c == '\r' {
            self.assert_crlf();
            return '\n';
        }
        c
    }

    pub fn next(&mut self) {
        self.read();
    }

    pub fn back(&mut self) {
        if self.ofs == 0 {
            panic!("back at start")
        }
        self.ofs -= 1;
        if self.get() == '\n' {
            if self.ofs > 0 && self.buf[self.ofs - 1] == b'\r' {
                self.ofs -= 1;
            }
            self.line -= 1;
        }
    }

    pub fn read(&mut self) -> char {
        #[allow(unused_mut)]
        let mut c = self.get();
        #[cfg(feature = "crlf")]
        if c == '\r' {
            self.assert_crlf();
            self.ofs += 1;
            c = '\n';
        }
        if c == '\n' {
            self.line += 1;
        }
        if self.ofs == self.buf.len() {
            panic!("scanned past end")
        }
        self.ofs += 1;
        c
    }

    /// Moves to the next byte that can end a binding's text or begin an escape
    /// in it. Most of a manifest is long command lines.
    pub fn skip_literal(&mut self) {
        #[cfg(not(feature = "crlf"))]
        if let Some(at) = memchr::memchr3(b'\0', b'\n', b'$', &self.buf[self.ofs..]) {
            self.ofs += at;
        }
    }

    /// Moves to the last byte of `text`, which is on one line but for that byte,
    /// where the input goes on with it.
    pub fn passes(&mut self, text: &str) -> bool {
        let found = self.buf[self.ofs..].starts_with(text.as_bytes());
        if found {
            self.ofs += text.len() - 1;
        }
        found
    }

    pub fn skip(&mut self, ch: char) -> bool {
        if self.read() != ch {
            self.back();
            return false;
        }
        true
    }

    pub fn skip_spaces(&mut self) {
        while self.skip(' ') {}
    }

    pub fn expect(&mut self, ch: char) -> ParseResult<()> {
        let r = self.read();
        if r != ch {
            self.back();
            return self.parse_error(format!("expected {:?}, got {:?}", ch, r));
        }
        Ok(())
    }

    pub fn parse_error<T, S: Into<String>>(&self, msg: S) -> ParseResult<T> {
        Err(ParseError {
            msg: msg.into(),
            ofs: self.ofs,
        })
    }

    pub fn format_parse_error(&self, filename: &Path, err: ParseError) -> String {
        let mut ofs = 0;
        let lines = self.buf.split(|&c| c == b'\n');
        for (line_number, line) in lines.enumerate() {
            if ofs + line.len() >= err.ofs {
                let mut msg = "parse error: ".to_string();
                msg.push_str(&err.msg);
                msg.push('\n');

                let prefix = format!("{}:{}: ", filename.display(), line_number + 1);
                msg.push_str(&prefix);

                let line = String::from_utf8_lossy(line);
                let mut context = line.trim_end_matches('\0');
                let at = context.floor_char_boundary(err.ofs - ofs);
                let mut col = context[..at].chars().count();
                if at >= 40 {
                    // Trim beginning of line to fit it on screen.
                    msg.push_str("...");
                    let start = context.floor_char_boundary(at - 20);
                    col = 3 + context[start..at].chars().count();
                    context = &context[start..];
                }
                if context.len() > 40 {
                    context = &context[..context.floor_char_boundary(40)];
                    msg.push_str(context);
                    msg.push_str("...");
                } else {
                    msg.push_str(context);
                }
                msg.push('\n');

                msg.push_str(&" ".repeat(prefix.len() + col));
                msg.push_str("^\n");
                return msg;
            }
            ofs += line.len() + 1;
        }
        panic!("invalid offset when formatting error")
    }
}

/// `buf` as text: an error names the first byte that is not UTF-8.
pub fn check_utf8(buf: &[u8]) -> std::io::Result<&str> {
    std::str::from_utf8(buf).map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("not UTF-8 at byte {}", e.valid_up_to()),
        )
    })
}

/// Scanner wants its input buffer to end in a trailing nul.
/// This function is like std::fs::read() but appends a nul, efficiently.
pub fn read_file_with_nul(path: &Path) -> std::io::Result<String> {
    // Using std::fs::read() to read the file and then pushing a nul on the end
    // causes us to allocate a buffer the size of the file, then grow it to push
    // the nul, copying the entire file(!).  So instead create a buffer of the
    // right size up front.
    let mut file = std::fs::File::open(path)?;
    let size = file.metadata()?.len() as usize;
    let mut bytes = Vec::with_capacity(size + 1);
    // read_to_end fills the spare capacity we just reserved, so this keeps the
    // single-allocation property the comment above is about while leaving the
    // buffer initialised. The previous version reserved and then set_len'd,
    // which handed uninitialised bytes to safe code - clippy::uninit_vec, and
    // undefined behaviour rather than a lint's opinion. It also read exactly
    // `size` bytes, so a file that grew between the metadata call and the read
    // was silently truncated; read_to_end takes whatever is there.
    file.read_to_end(&mut bytes)?;
    // read_exact used to catch a file that SHRANK between the metadata call
    // and the read - it returned UnexpectedEof and the load failed loudly.
    // read_to_end returns the short content and Ok, and a truncated
    // build.ninja usually still parses, as a smaller valid graph: fewer
    // targets built and no error anywhere. Keeping the check keeps the loud
    // failure while the grow case stays fixed.
    if bytes.len() < size {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            format!(
                "{}: shrank during read ({size} bytes at stat, {} read)",
                path.display(),
                bytes.len()
            ),
        ));
    }
    let mut text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) => replace_in_display_text(e.as_bytes())?,
    };
    text.push('\0');
    Ok(text)
}

/// `bytes` with what is not UTF-8 replaced where ninja only shows it: in a
/// comment, and in a `description`, which CMake spells `DESC` and fills with a
/// project's `COMMENT` as its author encoded it. Anywhere else the bytes name
/// a file or reach a command, so they are an error, not a guess.
fn replace_in_display_text(bytes: &[u8]) -> std::io::Result<String> {
    let mut out = String::with_capacity(bytes.len());
    let mut continued = false;
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        let text = line.trim_ascii_start();
        let shown = text.starts_with(b"#")
            || [b"description".as_slice(), b"DESC"].iter().any(|name| {
                text.strip_prefix(*name)
                    .is_some_and(|rest| rest.trim_ascii_start().starts_with(b"="))
            });
        match std::str::from_utf8(line) {
            Err(_) if shown && !continued => out.push_str(&String::from_utf8_lossy(line)),
            // The whole buffer names the byte's place in the file.
            Err(_) => return check_utf8(bytes).map(|_| out),
            Ok(line) => out.push_str(line),
        }
        continued = line.trim_ascii_end().ends_with(b"$");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_file_with_nul_appends_nul_and_keeps_contents() {
        // tempfile is already a dev-dependency and tests/e2e/mod.rs already
        // uses it; hand-rolling a temp dir here would be reinventing it.
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path();
        let path = dir.join("input.ninja");
        std::fs::write(&path, b"rule cc\n  command = cc\n").unwrap();

        let bytes = read_file_with_nul(&path).unwrap();
        assert_eq!(bytes, "rule cc\n  command = cc\n\0");

        // An empty file is the case the old set_len path was least obviously
        // correct for, and it is a real ninja input.
        let empty = dir.join("empty.ninja");
        std::fs::write(&empty, b"").unwrap();
        assert_eq!(read_file_with_nul(&empty).unwrap(), "\0");

        // The single-allocation property this function exists for, measured
        // rather than asserted in prose: capacity is still exactly size + 1.
        let again = read_file_with_nul(&path).unwrap();
        assert_eq!(again.capacity(), again.len());
    }

    /// Slices of the buffer become `&str` unchecked, so text that is not UTF-8
    /// is refused where it is read, naming the place.
    #[test]
    fn read_file_with_nul_refuses_text_that_is_not_utf8() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("latin1.ninja");
        std::fs::write(&path, b"x = 1\nbuild caf\xe9: cc\n").unwrap();
        let err = read_file_with_nul(&path).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        assert_eq!(err.to_string(), "not UTF-8 at byte 15");
    }

    /// An old project's comment must not stop its build, as it does not stop
    /// ninja's. A command keeps its bytes or is refused.
    #[test]
    fn read_file_with_nul_reads_display_text_in_any_encoding() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("build.ninja");
        let read = |text: &[u8]| {
            std::fs::write(&path, text).unwrap();
            read_file_with_nul(&path)
        };
        for (text, want) in [
            (&b"# caf\xe9\nx = 1\n"[..], "# caf\u{fffd}\nx = 1\n\0"),
            (b"  DESC = caf\xe9\n", "  DESC = caf\u{fffd}\n\0"),
            (b"  description=\xe9\n", "  description=\u{fffd}\n\0"),
        ] {
            assert_eq!(read(text).unwrap(), want);
        }
        for text in [
            &b"  command = echo \xe9\n"[..],
            b"  DESCRIBE = \xe9\n",
            b"  command = echo $\n  # \xe9\n",
            b"  DESC = \xe9\n  command = echo \xe9\n",
        ] {
            assert!(read(text).is_err(), "{text:?}");
        }
    }

    /// The context line is cut to fit the screen, never through a character.
    #[test]
    fn parse_error_context_is_cut_between_characters() {
        for lead in 0..4 {
            let line = format!("{}{}\0", "a".repeat(lead), "\u{20ac}".repeat(40));
            let mut scanner = Scanner::new(&line);
            for ofs in 0..line.len() {
                scanner.ofs = ofs;
                let err = scanner.parse_error::<(), _>("m").unwrap_err();
                scanner.format_parse_error(Path::new("f"), err);
            }
        }
    }

    /// The caret stands under the character the error names, wherever the line
    /// was cut, and only a cut line ends in dots.
    #[test]
    fn parse_error_caret_stands_under_its_character() {
        for len in [1, 39, 40, 41, 60, 61, 100] {
            let line: String = ('0'..='z').cycle().take(len).collect();
            let text = format!("first\n{line}\0");
            let mut scanner = Scanner::new(&text);
            for at in 0..len {
                scanner.ofs = 6 + at;
                let err = scanner.parse_error::<(), _>("m").unwrap_err();
                let msg = scanner.format_parse_error(Path::new("f"), err);
                let shown: Vec<&str> = msg.lines().collect();
                assert_eq!(shown[0], "parse error: m");
                let caret = shown[2].find('^').unwrap();
                assert_eq!(shown[1].as_bytes()[caret], line.as_bytes()[at], "{msg}");
                let start = if at >= 40 { at - 20 } else { 0 };
                let end = len.min(start + 40);
                let dots = |cut: bool| if cut { "..." } else { "" };
                let want = ["f:2: ", dots(start > 0), &line[start..end], dots(end < len)];
                assert_eq!(shown[1], want.concat());
            }
        }
    }

    #[test]
    fn scanner() {
        let buf = "1\n12\n\0";
        let mut s = Scanner::new(buf);
        assert_eq!(s.peek(), '1');
        s.next();
        assert_eq!(s.read(), '\n');
        assert_eq!(s.line, 2);
        assert_eq!(s.peek(), '1');

        s.back();
        assert_eq!(s.line, 1);
        assert_eq!(s.read(), '\n');
    }
}
