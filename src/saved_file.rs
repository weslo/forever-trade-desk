//! Reads the files addons save their data in. It takes them as data and never runs them.
//!
//! The game writes these files as Lua, always in the same way, and `docs/data-sources.md` says how. A file that
//! can't be read like that is refused, and so is one that's too big or nested too deep.

use std::borrow::Cow;
use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// The biggest file the app reads, in bytes: 200 MB.
pub const MAX_SIZE: u64 = 200 * MB;

/// How many tables can be inside each other. Lua itself stops at 200, so the game can't read more either.
pub const MAX_DEPTH: usize = 200;

/// As Windows counts them.
const MB: u64 = 1024 * 1024;

/// Gets everything in a saved file. The game can write to it, replace it or delete it at the same time.
pub fn load(path: &Path) -> Result<Vec<u8>, Error> {
    // For reading only. On Windows, this also lets other programs change or move the file while it's open.
    contents(File::open(path)?)
}

fn contents(file: File) -> Result<Vec<u8>, Error> {
    let size = file.metadata()?.len();
    if size > MAX_SIZE {
        return Err(Error::TooBig { size });
    }
    let mut bytes = Vec::with_capacity(size as usize);
    // The game may be adding to it, so the limit counts here too
    file.take(MAX_SIZE).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Goes through the values in a saved file, one at a time.
///
/// ```
/// use forever_trade_desk::saved_file::{Key::*, SavedFile, Value};
///
/// let mut file = SavedFile::new(br#"MyAddonDB = { ["prices"] = { [2589] = "1c", }, }"#);
/// while let Some((path, value)) = file.next_value()? {
///     match (path, value) {
///         ([Text(b"MyAddonDB"), Text(b"prices"), Number(item)], Value::Text(price)) => {
///             assert_eq!((*item, &*price), (2589.0, &b"1c"[..]));
///         }
///         _ => {} // anything else in the file
///     }
/// }
/// # Ok::<(), forever_trade_desk::saved_file::Error>(())
/// ```
pub struct SavedFile<'a> {
    bytes: &'a [u8],
    /// Where the next byte to read is
    at: usize,
    /// The key of each open table, then the key of the last value
    path: Vec<Key<'a>>,
    /// How many values without a key each open table has had
    open: Vec<usize>,
}

/// One step on the way to a value. The first is the name the addon saves its data under.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key<'a> {
    /// As the file has it, so a quote inside it still has its backslash
    Text(&'a [u8]),
    /// A number, or the place in a list, counted from 1
    Number(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value<'a> {
    Nil,
    Bool(bool),
    /// Never infinite, and always a number
    Number(f64),
    /// Bytes, because some addons save binary data
    Text(Cow<'a, [u8]>),
}

impl<'a> SavedFile<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            at: 0,
            path: Vec::new(),
            open: Vec::new(),
        }
    }

    /// The next value and the keys that lead to it, or `None` at the end of the file.
    ///
    /// An error can come after good values, so don't keep any of them before the end.
    pub fn next_value(&mut self) -> Result<Option<(&[Key<'a>], Value<'a>)>, Error> {
        loop {
            self.path.truncate(self.open.len());
            let key = match (self.next_byte(), self.open.last_mut()) {
                (None, None) => return Ok(None),
                (Some(_), None) => self.name()?,
                (Some(b'}'), Some(_)) => {
                    self.at += 1;
                    self.open.pop();
                    self.end_value()?;
                    continue;
                }
                (Some(b'['), Some(_)) => self.key()?,
                (_, Some(count)) => {
                    *count += 1;
                    Key::Number(*count as f64)
                }
            };
            self.path.push(key);

            if self.next_byte() == Some(b'{') {
                if self.open.len() == MAX_DEPTH {
                    return Err(Error::TooDeep);
                }
                self.at += 1;
                self.open.push(0);
                continue;
            }
            let value = self.value()?;
            self.end_value()?;
            return Ok(Some((&self.path, value)));
        }
    }

    /// `MyAddonDB =`
    fn name(&mut self) -> Result<Key<'a>, Error> {
        let name = self.word()?;
        self.expect(b'=')?;
        Ok(Key::Text(name))
    }

    /// `["prices"] =` or `[2589] =`
    fn key(&mut self) -> Result<Key<'a>, Error> {
        self.expect(b'[')?;
        let first = self.next_byte();
        let at = self.at;
        let key = match first {
            Some(b'"') => Key::Text(self.quoted()?),
            _ => Key::Number(number(self.word()?).ok_or(Error::Damaged { at })?),
        };
        self.expect(b']')?;
        self.expect(b'=')?;
        Ok(key)
    }

    fn value(&mut self) -> Result<Value<'a>, Error> {
        let first = self.next_byte();
        let at = self.at;
        let value = match first {
            Some(b'"') => unescape(self.quoted()?).map(Value::Text),
            _ => match self.word()? {
                b"nil" => Some(Value::Nil),
                b"true" => Some(Value::Bool(true)),
                b"false" => Some(Value::Bool(false)),
                word => number(word).map(Value::Number),
            },
        };
        value.ok_or(Error::Damaged { at })
    }

    /// A value in a table has a comma after it. The last one can do without.
    fn end_value(&mut self) -> Result<(), Error> {
        if self.open.is_empty() || self.next_byte() == Some(b'}') {
            return Ok(());
        }
        self.expect(b',')
    }

    /// A name, a number, `nil`, `true` or `false`
    fn word(&mut self) -> Result<&'a [u8], Error> {
        let rest = self.bytes.get(self.at..).unwrap_or_default();
        let is_part = |b: &u8| b.is_ascii_alphanumeric() || b"_.+-".contains(b);
        match rest.iter().position(|b| !is_part(b)) {
            Some(0) => Err(Error::Damaged { at: self.at }),
            Some(length) => {
                self.at += length;
                Ok(&rest[..length])
            }
            // The game ends every line, so a word that ends with the file may have been cut short
            None => Err(Error::EndsEarly),
        }
    }

    /// Text between quotes, as the file has it
    fn quoted(&mut self) -> Result<&'a [u8], Error> {
        self.expect(b'"')?;
        let start = self.at;
        loop {
            match self.bytes.get(self.at) {
                Some(b'"') => break,
                // The byte after a backslash never ends the text
                Some(b'\\') => self.at += 2,
                // The game writes a line break as `\n` or `\r`
                Some(b'\n' | b'\r') => return Err(Error::Damaged { at: self.at }),
                Some(_) => self.at += 1,
                None => return Err(Error::EndsEarly),
            }
        }
        self.at += 1;
        Ok(&self.bytes[start..self.at - 1])
    }

    fn expect(&mut self, byte: u8) -> Result<(), Error> {
        match self.next_byte() {
            Some(next) if next == byte => {
                self.at += 1;
                Ok(())
            }
            Some(_) => Err(Error::Damaged { at: self.at }),
            None => Err(Error::EndsEarly),
        }
    }

    /// The next byte that isn't space
    fn next_byte(&mut self) -> Option<u8> {
        loop {
            let byte = *self.bytes.get(self.at)?;
            if !byte.is_ascii_whitespace() {
                return Some(byte);
            }
            self.at += 1;
        }
    }
}

fn number(word: &[u8]) -> Option<f64> {
    let number: f64 = std::str::from_utf8(word).ok()?.parse().ok()?;
    number.is_finite().then_some(number)
}

/// What text stands for. `\"` is a quote, `\n` a line break and `\65` the byte 65, as in Lua.
fn unescape(text: &[u8]) -> Option<Cow<'_, [u8]>> {
    if !text.contains(&b'\\') {
        return Some(Cow::Borrowed(text));
    }
    let mut plain = Vec::with_capacity(text.len());
    let mut bytes = text.iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            plain.push(byte);
            continue;
        }
        plain.push(match bytes.next()? {
            b'a' => 0x07,
            b'b' => 0x08,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 0x0b,
            b'f' => 0x0c,
            b'r' => b'\r',
            digit @ b'0'..=b'9' => {
                let mut code = u16::from(digit - b'0');
                for _ in 0..2 {
                    if let Some(digit) = bytes.next_if(u8::is_ascii_digit) {
                        code = code * 10 + u16::from(digit - b'0');
                    }
                }
                u8::try_from(code).ok()?
            }
            same @ (b'"' | b'\\') => same,
            _ => return None,
        });
    }
    Some(Cow::Owned(plain))
}

/// Why a file can't be read. It never holds anything from the file, or its path.
#[derive(Debug)]
pub enum Error {
    /// The file can't be opened. It's also missing for a moment whenever the game saves.
    System(io::Error),
    /// More than [`MAX_SIZE`]
    TooBig { size: u64 },
    /// More than [`MAX_DEPTH`]
    TooDeep,
    /// The game may still be writing it
    EndsEarly,
    /// The game never writes this. `at` counts bytes from the start of the file.
    Damaged { at: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::System(error) => error.fmt(f),
            Self::TooBig { size } => {
                let (size, limit) = (size.div_ceil(MB), MAX_SIZE / MB);
                write!(f, "It's {size} MB, and the limit is {limit} MB.")
            }
            Self::TooDeep => write!(f, "It has more than {MAX_DEPTH} tables inside each other."),
            Self::EndsEarly => write!(f, "It stops in the middle."),
            Self::Damaged { at } => write!(f, "It's damaged at byte {at}."),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::System(error)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::SystemTime;

    use super::*;

    /// A made-up file with everything the game writes. In a real one, every line ends with `\r\n`.
    const SAVED: &str = r#"
ForeverTradingDB = {
["realms"] = {
["eu-normal-Alliance"] = {
["days"] = {
[2589] = "1zu,2s,2t,2r,2s,b4,3;1zv,2s,,,2w,a1,2;",
[-41] = "",
},
["scans"] = {
{
["t"] = 1798500000,
},
{
["t"] = 1798503600.5,
},
},
["books"] = {
},
},
},
["names"] = {
[2589] = "\"Linen\" \\ Cloth\r\n",
},
["list"] = {
"first",
nil,
true,
false,
-1.5e-07,
},
}
ForeverTradingOther = nil
"#;

    fn saved() -> Vec<u8> {
        SAVED.replace('\n', "\r\n").into_bytes()
    }

    /// Every value in a file as a line of text, such as `MyAddonDB/prices/2589 = "1c"`
    fn read(bytes: &[u8]) -> Result<Vec<String>, Error> {
        let mut file = SavedFile::new(bytes);
        let mut lines = Vec::new();
        while let Some((path, value)) = file.next_value()? {
            let keys: Vec<_> = path
                .iter()
                .map(|key| match key {
                    Key::Text(text) => text.escape_ascii().to_string(),
                    Key::Number(number) => number.to_string(),
                })
                .collect();
            let value = match value {
                Value::Text(text) => format!("\"{}\"", text.escape_ascii()),
                Value::Number(number) => number.to_string(),
                other => format!("{other:?}"),
            };
            lines.push(format!("{} = {value}", keys.join("/")));
        }
        Ok(lines)
    }

    #[test]
    fn reads_everything_the_game_writes() {
        let lines = [
            r#"ForeverTradingDB/realms/eu-normal-Alliance/days/2589 = "1zu,2s,2t,2r,2s,b4,3;1zv,2s,,,2w,a1,2;""#,
            r#"ForeverTradingDB/realms/eu-normal-Alliance/days/-41 = """#,
            "ForeverTradingDB/realms/eu-normal-Alliance/scans/1/t = 1798500000",
            "ForeverTradingDB/realms/eu-normal-Alliance/scans/2/t = 1798503600.5",
            r#"ForeverTradingDB/names/2589 = "\"Linen\" \\ Cloth\r\n""#,
            r#"ForeverTradingDB/list/1 = "first""#,
            "ForeverTradingDB/list/2 = Nil",
            "ForeverTradingDB/list/3 = Bool(true)",
            "ForeverTradingDB/list/4 = Bool(false)",
            "ForeverTradingDB/list/5 = -0.00000015",
            "ForeverTradingOther = Nil",
        ];
        assert_eq!(read(&saved()).unwrap(), lines);
    }

    #[test]
    fn keeps_binary_data_as_it_is() {
        let mut file = SavedFile::new(b"A = \"\x00\x01\x1a\xff\\0\\0009\\255\\n\\\\n\"\n");
        let (_, value) = file.next_value().unwrap().unwrap();
        let bytes = b"\x00\x01\x1a\xff\x00\x009\xff\n\\n";
        assert_eq!(value, Value::Text(bytes.into()));
    }

    #[test]
    fn a_file_cut_short_anywhere_ends_early() {
        let saved = saved();
        let mut looks_whole = Vec::new();
        for length in 0..saved.len() {
            match read(&saved[..length]) {
                Err(Error::EndsEarly) => {}
                Ok(_) => looks_whole.push(length),
                Err(error) => panic!("cut to {length} bytes: {error}"),
            }
        }
        // Between two names, nothing shows that there's more to come
        let second = saved.len() - "ForeverTradingOther = nil\r\n".len();
        let end = saved.len() - 1;
        assert_eq!(looks_whole, [0, 1, 2, second - 2, second - 1, second, end]);
    }

    #[test]
    fn no_damaged_byte_can_crash_it() {
        let mut saved = saved();
        for at in 0..saved.len() {
            let good = saved[at];
            for byte in 0..=u8::MAX {
                saved[at] = byte;
                let mut file = SavedFile::new(&saved);
                while let Ok(Some(_)) = file.next_value() {}
            }
            saved[at] = good;
        }
    }

    #[test]
    fn carrying_on_after_an_error_cannot_crash_it() {
        let saved = saved();
        for length in 0..saved.len() {
            let mut file = SavedFile::new(&saved[..length]);
            while let Ok(Some(_)) = file.next_value() {}
            let _ = file.next_value();
        }
    }

    #[test]
    fn refuses_what_the_game_never_writes() {
        let files: &[(&[u8], usize)] = &[
            // What a power cut can leave behind
            (b"\0\0\0\0", 0),
            // Saved again by a text editor
            (b"\xef\xbb\xbfA = 1\n", 0),
            // Something missing
            (b"A 1\n", 2),
            (b"A = {\n1 2,\n}\n", 8),
            (b"A = {\n,\n}\n", 6),
            (b"A = {\n[\"b\"] 1,\n}\n", 12),
            (b"A = {\n[\"b\" = 1,\n}\n", 11),
            // Something extra
            (b"}\n", 0),
            (b"A = 1 }\n", 6),
            // Lua that does something, or that the game writes in another way
            (b"A = 1 + 1\n", 8),
            (b"A = print(1)\n", 4),
            (b"A = 'b'\n", 4),
            (b"A = {\nb = 1,\n}\n", 6),
            (b"A = {\n[true] = 1,\n}\n", 7),
            // Not a number, or an infinite one
            (b"A = 1.2.3\n", 4),
            (b"A = nan\n", 4),
            (b"A = 1e999\n", 4),
            // Text with a line break, a byte over 255 or an unknown escape
            (b"A = \"b\nc\"\n", 6),
            (b"A = \"\\256\"\n", 4),
            (b"A = \"\\q\"\n", 4),
        ];
        for (file, place) in files {
            let result = read(file);
            let Err(Error::Damaged { at }) = result else {
                panic!("{}: {result:?}", file.escape_ascii());
            };
            assert_eq!(at, *place, "{}", file.escape_ascii());
        }
    }

    #[test]
    fn refuses_a_file_that_is_too_deep() {
        let nested = |depth| format!("A = {}{}\n", "{".repeat(depth), "}".repeat(depth));
        assert!(read(nested(MAX_DEPTH).as_bytes()).is_ok());
        let error = read(nested(MAX_DEPTH + 1).as_bytes()).unwrap_err();
        assert!(matches!(error, Error::TooDeep));
        assert_eq!(
            error.to_string(),
            "It has more than 200 tables inside each other."
        );
    }

    #[test]
    fn refuses_a_file_that_is_too_big() {
        let game = GameFolder::new("too-big");
        let path = game.file("ForeverTrading.lua");
        File::create(&path).unwrap().set_len(MAX_SIZE + 1).unwrap();
        let error = load(&path).unwrap_err();
        assert!(matches!(error, Error::TooBig { .. }));
        assert_eq!(error.to_string(), "It's 201 MB, and the limit is 200 MB.");
    }

    #[test]
    fn reading_changes_nothing_in_the_games_folder() {
        let game = GameFolder::new("reading");
        let saved = saved();
        fs::write(game.file("Whole.lua"), &saved).unwrap();
        fs::write(game.file("HalfWritten.lua"), &saved[..99]).unwrap();
        fs::write(game.file("Damaged.lua"), [0; 99]).unwrap();
        fs::write(game.file("Empty.lua"), "").unwrap();

        let before = game.everything();
        assert!(read(&load(&game.file("Whole.lua")).unwrap()).is_ok());
        assert!(read(&load(&game.file("HalfWritten.lua")).unwrap()).is_err());
        assert!(read(&load(&game.file("Damaged.lua")).unwrap()).is_err());
        assert!(
            read(&load(&game.file("Empty.lua")).unwrap())
                .unwrap()
                .is_empty()
        );
        assert!(is_missing(load(&game.file("Missing.lua"))));
        assert_eq!(game.everything(), before);
    }

    #[test]
    fn the_game_can_save_while_a_file_is_being_read() {
        let game = GameFolder::new("saving");
        let path = game.file("ForeverTrading.lua");
        fs::write(&path, saved()).unwrap();
        let being_read = File::open(&path).unwrap();

        // The game puts the old file aside, then writes a new one
        fs::rename(&path, game.file("ForeverTrading.lua.bak")).unwrap();
        assert!(is_missing(load(&path)));
        fs::write(&path, "A = 1\r\n").unwrap();

        assert_eq!(contents(being_read).unwrap(), saved());
        assert_eq!(load(&path).unwrap(), b"A = 1\r\n");
    }

    fn is_missing(file: Result<Vec<u8>, Error>) -> bool {
        matches!(file, Err(Error::System(error)) if error.kind() == io::ErrorKind::NotFound)
    }

    /// A made-up game folder. It's deleted when the test ends.
    struct GameFolder(PathBuf);

    impl GameFolder {
        fn new(test: &str) -> Self {
            let name = format!("forever-trade-desk-{}-{test}", std::process::id());
            let folder = Self(std::env::temp_dir().join(name));
            fs::create_dir_all(folder.file("")).unwrap();
            folder
        }

        /// Where the game keeps an addon's file
        fn file(&self, name: &str) -> PathBuf {
            let account = self.0.join("WTF").join("Account").join("MADE-UP");
            account.join("SavedVariables").join(name)
        }

        /// Every file and folder, when it last changed, and what's in it
        fn everything(&self) -> Vec<(PathBuf, SystemTime, Vec<u8>)> {
            let mut found = Vec::new();
            let mut folders = vec![self.0.clone()];
            while let Some(folder) = folders.pop() {
                for entry in fs::read_dir(folder).unwrap() {
                    let path = entry.unwrap().path();
                    let changed = fs::metadata(&path).unwrap().modified().unwrap();
                    let mut bytes = Vec::new();
                    if path.is_dir() {
                        folders.push(path.clone());
                    } else {
                        bytes = fs::read(&path).unwrap();
                    }
                    found.push((path, changed, bytes));
                }
            }
            found.sort();
            found
        }
    }

    impl Drop for GameFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
