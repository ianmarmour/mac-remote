//! The keyed archives that describe a focused text field and the changes to it.

use std::io::Cursor;

use plist::{Dictionary, Uid, Value};

use crate::error::{Error, Result};

/// The entry that holds an archive's objects.
const OBJECTS: &str = "$objects";
/// The entry that refers to an archive's root objects.
const TOP: &str = "$top";
/// The entry that refers to an object's class.
const CLASS: &str = "$class";
/// The root object of an archive that changes a text field.
const OPERATIONS: &str = "textOperations";
/// The error for an archive with an unexpected structure.
const MALFORMED: Error = Error::Protocol("a text field can't be read");

/// Whether a text field on the Apple TV has focus.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum TextFocus {
    /// No text field has focus.
    #[default]
    Unfocused,
    /// A text field has focus and contains this text.
    Focused(String),
}

/// A focused text field.
#[derive(Debug, PartialEq, Eq)]
pub struct TextField {
    /// Identifies the field to the Apple TV.
    session: Vec<u8>,
    /// The text before the cursor.
    pub text: String,
}

impl TextField {
    /// Reads the archive that announces a text field.
    pub fn decode(archive: &[u8]) -> Result<Self> {
        let archive = Archive::decode(archive)?;
        let session = match archive.find(&["sessionUUID"]) {
            Some(Value::Data(session)) => session,
            _ => archive
                .find(&["sessionUUID", "NS.uuidbytes"])
                .and_then(Value::as_data)
                .ok_or(MALFORMED)?,
        };
        let text = archive
            .find(&["documentState", "docSt", "contextBeforeInput"])
            .and_then(Value::as_string)
            .unwrap_or_default();
        Ok(Self {
            session: session.to_vec(),
            text: text.to_owned(),
        })
    }

    /// Returns the archive that removes the field's text.
    pub fn clear(&self) -> Result<Vec<u8>> {
        self.change(Change::Replace, "")
    }

    /// Returns the archive that types into the field.
    pub fn insert(&self, text: &str) -> Result<Vec<u8>> {
        self.change(Change::Insert, text)
    }

    /// Returns an archive that changes the field.
    fn change(&self, change: Change, text: &str) -> Result<Vec<u8>> {
        let mut operation = vec![
            ("keyboardOutput", reference(2)),
            ("targetSessionUUID", reference(3)),
            (CLASS, reference(6)),
        ];
        let mut output = vec![(CLASS, reference(5))];
        match change {
            Change::Replace => operation.push(("textToAssert", reference(7))),
            Change::Insert => output.push(("insertionText", reference(7))),
        }
        let session = dictionary([
            ("NS.uuidbytes", Value::Data(self.session.clone())),
            (CLASS, reference(4)),
        ]);
        encode(
            [(OPERATIONS, reference(1))],
            vec![
                dictionary(operation),
                dictionary(output),
                session,
                class("NSUUID"),
                class("TIKeyboardOutput"),
                class("RTITextOperations"),
                text.into(),
            ],
        )
    }
}

/// How new text relates to the text already in a field.
#[derive(Debug, Clone, Copy)]
enum Change {
    /// The new text replaces the existing text.
    Replace,
    /// The new text goes after the existing text.
    Insert,
}

/// Returns an archive with the given root references and the objects after `$null`.
fn encode<'a>(
    top: impl IntoIterator<Item = (&'a str, Value)>,
    objects: Vec<Value>,
) -> Result<Vec<u8>> {
    let objects = [vec!["$null".into()], objects].concat();
    let archive = dictionary([
        ("$version", 100_000.into()),
        ("$archiver", "RTIKeyedArchiver".into()),
        (TOP, dictionary(top)),
        (OBJECTS, Value::Array(objects)),
    ]);
    let mut output = Vec::new();
    archive
        .to_writer_binary(&mut output)
        .map_err(|_| MALFORMED)?;
    Ok(output)
}

/// Returns a dictionary value.
fn dictionary<'a>(entries: impl IntoIterator<Item = (&'a str, Value)>) -> Value {
    let entries = entries.into_iter();
    Value::Dictionary(
        entries
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

/// Returns the description of a class that derives from `NSObject`.
fn class(name: &str) -> Value {
    dictionary([
        ("$classname", name.into()),
        (
            "$classes",
            Value::Array(vec![name.into(), "NSObject".into()]),
        ),
    ])
}

/// Returns a reference to another object of the archive.
fn reference(index: u64) -> Value {
    Value::Uid(Uid::new(index))
}

/// A parsed archive.
struct Archive(Dictionary);

impl Archive {
    /// Parses an archive.
    fn decode(archive: &[u8]) -> Result<Self> {
        match Value::from_reader(Cursor::new(archive)) {
            Ok(Value::Dictionary(archive)) => Ok(Self(archive)),
            _ => Err(MALFORMED),
        }
    }

    /// Follows a path of keys from the root, resolving references on the way.
    fn find(&self, path: &[&str]) -> Option<&Value> {
        let objects = self.0.get(OBJECTS)?.as_array()?;
        path.iter().try_fold(self.0.get(TOP)?, |object, key| {
            match object.as_dictionary()?.get(key)? {
                Value::Uid(uid) => objects.get(usize::try_from(uid.get()).ok()?),
                value => Some(value),
            }
        })
    }
}

/// The Apple TV's side of text input.
#[cfg(any(test, feature = "fake"))]
pub mod server {
    use super::*;

    /// Returns the archive that announces a text field.
    pub fn announce(session: &[u8], text: &str) -> Result<Vec<u8>> {
        encode(
            [
                ("sessionUUID", reference(1)),
                ("documentState", reference(2)),
            ],
            vec![
                Value::Data(session.to_vec()),
                dictionary([("docSt", reference(3))]),
                dictionary([("contextBeforeInput", reference(4))]),
                text.into(),
            ],
        )
    }

    /// Returns `text` after the change an archive describes, if it targets `session`.
    pub fn apply(archive: &[u8], session: &[u8], mut text: String) -> Result<String> {
        let archive = Archive::decode(archive)?;
        let target = archive.find(&[OPERATIONS, "targetSessionUUID", "NS.uuidbytes"]);
        if target.and_then(Value::as_data) != Some(session) {
            return Err(Error::Protocol("the text field is gone"));
        }
        if let Some(assertion) = archive.find(&[OPERATIONS, "textToAssert"]) {
            text = assertion.as_string().unwrap_or_default().to_owned();
        }
        let insertion = archive.find(&[OPERATIONS, "keyboardOutput", "insertionText"]);
        Ok(text + insertion.and_then(Value::as_string).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Identifies the text field in the tests.
    const SESSION: &[u8] = b"0123456789abcdef";

    /// Returns a text field that contains "hello".
    fn field() -> TextField {
        TextField::decode(&server::announce(SESSION, "hello").unwrap()).unwrap()
    }

    #[test]
    fn announcements_carry_the_current_text() {
        assert_eq!(field().session, SESSION);
        assert_eq!(field().text, "hello");
    }

    #[test]
    fn text_is_inserted_after_the_existing_text() {
        let archive = field().insert(" wörld 📺").unwrap();
        let text = server::apply(&archive, SESSION, "hello".to_owned()).unwrap();
        assert_eq!(text, "hello wörld 📺");
    }

    #[test]
    fn clearing_removes_all_text() {
        let archive = field().clear().unwrap();
        let text = server::apply(&archive, SESSION, "hello".to_owned()).unwrap();
        assert_eq!(text, "");
    }

    #[test]
    fn changes_name_the_classes_tvos_expects() {
        let archive = Archive::decode(&field().insert("a").unwrap()).unwrap();
        let class_name = |path: &[&str]| {
            let path = [path, &[CLASS, "$classname"]].concat();
            archive.find(&path).and_then(Value::as_string)
        };
        assert_eq!(class_name(&[OPERATIONS]), Some("RTITextOperations"));
        assert_eq!(
            class_name(&[OPERATIONS, "keyboardOutput"]),
            Some("TIKeyboardOutput")
        );
        assert_eq!(
            class_name(&[OPERATIONS, "targetSessionUUID"]),
            Some("NSUUID")
        );
    }

    #[test]
    fn malformed_archives_are_rejected() {
        assert!(TextField::decode(b"").is_err());
        assert!(TextField::decode(b"bplist00").is_err());
        let without_session = encode([], vec![]).unwrap();
        assert!(TextField::decode(&without_session).is_err());
    }
}
