use base64::{Engine, engine::general_purpose::STANDARD as base64_standard};
use quick_xml::{
    Error as XmlReaderError, Reader as EventReader, escape::resolve_xml_entity,
    events::Event as XmlEvent,
};
use std::io::{self, BufRead};

use crate::{
    Date, Integer,
    error::{Error, ErrorKind, FilePosition},
    stream::{Event, OwnedEvent},
};

pub struct XmlReader<R: BufRead> {
    buffer: Vec<u8>,
    started: bool,
    finished: bool,
    state: ReaderState<R>,
}

struct ReaderState<R: BufRead>(EventReader<R>);

enum ReadResult {
    XmlDecl,
    Event(OwnedEvent),
    Eof,
}

impl<R: BufRead> XmlReader<R> {
    pub fn new(reader: R) -> XmlReader<R> {
        let mut xml_reader = EventReader::from_reader(reader);
        let config = xml_reader.config_mut();
        config.trim_text(false);
        config.check_end_names = true;
        config.expand_empty_elements = true;

        XmlReader {
            buffer: Vec::new(),
            started: false,
            finished: false,
            state: ReaderState(xml_reader),
        }
    }

    pub fn into_inner(self) -> R {
        self.state.0.into_inner()
    }

    pub(crate) fn xml_doc_started(&self) -> bool {
        self.started
    }
}

impl From<XmlReaderError> for ErrorKind {
    fn from(err: XmlReaderError) -> Self {
        match err {
            XmlReaderError::Io(err) if err.kind() == io::ErrorKind::UnexpectedEof => {
                ErrorKind::UnexpectedEof
            }
            XmlReaderError::Io(err) => match std::sync::Arc::try_unwrap(err) {
                Ok(err) => ErrorKind::Io(err),
                Err(err) => ErrorKind::Io(io::Error::from(err.kind())),
            },
            XmlReaderError::Syntax(_) => ErrorKind::UnexpectedEof,
            XmlReaderError::IllFormed(_)
            | XmlReaderError::InvalidAttr(_)
            | XmlReaderError::Escape(_)
            | XmlReaderError::Namespace(_) => ErrorKind::InvalidXmlSyntax,
            XmlReaderError::Encoding(_) => ErrorKind::InvalidXmlUtf8,
        }
    }
}

impl<R: BufRead> Iterator for XmlReader<R> {
    type Item = Result<OwnedEvent, Error>;

    fn next(&mut self) -> Option<Result<OwnedEvent, Error>> {
        if self.finished {
            return None;
        }

        loop {
            match self.state.read_next(&mut self.buffer) {
                Ok(ReadResult::XmlDecl) => {
                    self.started = true;
                }
                Ok(ReadResult::Event(event)) => {
                    self.started = true;
                    return Some(Ok(event));
                }
                Ok(ReadResult::Eof) => {
                    self.started = true;
                    self.finished = true;
                    return None;
                }
                Err(err) => {
                    self.finished = true;
                    return Some(Err(err));
                }
            }
        }
    }
}

impl<R: BufRead> ReaderState<R> {
    fn xml_reader_pos(&self) -> FilePosition {
        let pos = self.0.buffer_position();
        FilePosition(pos)
    }

    fn with_pos(&self, kind: ErrorKind) -> Error {
        kind.with_position(self.xml_reader_pos())
    }

    fn read_xml_event<'buf>(&mut self, buffer: &'buf mut Vec<u8>) -> Result<XmlEvent<'buf>, Error> {
        let event = self.0.read_event_into(buffer);
        let pos = self.xml_reader_pos();
        event.map_err(|err| ErrorKind::from(err).with_position(pos))
    }

    /// Reads the text content of an element up to its closing tag.
    ///
    /// CDATA sections are included if `allow_cdata` is set, and are an error otherwise. Apple's
    /// Swift Foundation parser only accepts CDATA in `<string>` and `<key>`. CoreFoundation's older
    /// parser also accepts it in `<real>`, but we match Swift Foundation.
    fn read_content(&mut self, buffer: &mut Vec<u8>, allow_cdata: bool) -> Result<String, Error> {
        let mut content = String::new();
        loop {
            match self.read_xml_event(buffer)? {
                XmlEvent::Text(text) => content.push_str(text.as_ref()),
                XmlEvent::CData(text) if allow_cdata => content.push_str(text.as_ref()),
                XmlEvent::CData(_) => return Err(self.with_pos(ErrorKind::UnexpectedXmlCData)),
                XmlEvent::GeneralRef(bytes) => {
                    if let Some(ch) = bytes
                        .resolve_char_ref()
                        .map_err(|err| self.with_pos(ErrorKind::from(err)))?
                    {
                        content.push(ch);
                    } else if let Some(entity) = resolve_xml_entity(bytes.as_ref()) {
                        content.push_str(entity);
                    } else {
                        return Err(self.with_pos(ErrorKind::InvalidXmlSyntax));
                    }
                }
                XmlEvent::End(_) => {
                    break;
                }
                XmlEvent::Eof => return Err(self.with_pos(ErrorKind::UnclosedXmlElement)),
                XmlEvent::Start(_) => return Err(self.with_pos(ErrorKind::UnexpectedXmlOpeningTag)),
                XmlEvent::PI(_)
                | XmlEvent::Empty(_)
                | XmlEvent::Comment(_)
                | XmlEvent::Decl(_)
                | XmlEvent::DocType(_) => {
                    // skip
                }
            }
        }
        Ok(content)
    }

    fn read_next(&mut self, buffer: &mut Vec<u8>) -> Result<ReadResult, Error> {
        loop {
            match self.read_xml_event(buffer)? {
                XmlEvent::Decl(_) | XmlEvent::DocType(_) => return Ok(ReadResult::XmlDecl),
                XmlEvent::Start(name) => {
                    match name.local_name().as_ref() {
                        "plist" => {}
                        "array" => return Ok(ReadResult::Event(Event::StartArray(None))),
                        "dict" => return Ok(ReadResult::Event(Event::StartDictionary(None))),
                        "key" => {
                            return Ok(ReadResult::Event(Event::String(
                                self.read_content(buffer, true)?.into(),
                            )));
                        }
                        "data" => {
                            let mut encoded = self.read_content(buffer, false)?;
                            // Strip whitespace and line endings from input string
                            encoded.retain(|c| !c.is_ascii_whitespace());
                            let data = base64_standard
                                .decode(&encoded)
                                .map_err(|_| self.with_pos(ErrorKind::InvalidDataString))?;
                            return Ok(ReadResult::Event(Event::Data(data.into())));
                        }
                        "date" => {
                            let s = self.read_content(buffer, false)?;
                            let date = Date::from_xml_format(&s)
                                .map_err(|_| self.with_pos(ErrorKind::InvalidDateString))?;
                            return Ok(ReadResult::Event(Event::Date(date)));
                        }
                        "integer" => {
                            let s = self.read_content(buffer, false)?;
                            match Integer::from_str(&s) {
                                Ok(i) => return Ok(ReadResult::Event(Event::Integer(i))),
                                Err(_) => {
                                    return Err(self.with_pos(ErrorKind::InvalidIntegerString));
                                }
                            }
                        }
                        "real" => {
                            let s = self.read_content(buffer, false)?;
                            match s.parse() {
                                Ok(f) => return Ok(ReadResult::Event(Event::Real(f))),
                                Err(_) => return Err(self.with_pos(ErrorKind::InvalidRealString)),
                            }
                        }
                        "string" => {
                            return Ok(ReadResult::Event(Event::String(
                                self.read_content(buffer, true)?.into(),
                            )));
                        }
                        "true" => return Ok(ReadResult::Event(Event::Boolean(true))),
                        "false" => return Ok(ReadResult::Event(Event::Boolean(false))),
                        _ => return Err(self.with_pos(ErrorKind::UnknownXmlElement)),
                    }
                }
                XmlEvent::End(name) => match name.local_name().as_ref() {
                    "array" | "dict" => return Ok(ReadResult::Event(Event::EndCollection)),
                    _ => (),
                },
                XmlEvent::Eof => return Ok(ReadResult::Eof),
                XmlEvent::Text(text) => {
                    if !text.chars().all(char::is_whitespace) {
                        return Err(
                            self.with_pos(ErrorKind::UnexpectedXmlCharactersExpectedElement)
                        );
                    }
                }
                XmlEvent::GeneralRef(bytes) => {
                    if let Some(ch) = bytes
                        .resolve_char_ref()
                        .map_err(|err| self.with_pos(ErrorKind::from(err)))?
                    {
                        if ch.is_whitespace() {
                            continue;
                        }
                    } else {
                        if let Some(entity) = resolve_xml_entity(bytes.as_ref())
                            && entity.chars().all(char::is_whitespace)
                        {
                            continue;
                        }
                    }
                    return Err(self.with_pos(ErrorKind::UnexpectedXmlCharactersExpectedElement));
                }
                // Reject CDATA outside of text content to match Swift Foundation.
                XmlEvent::CData(_) => return Err(self.with_pos(ErrorKind::UnexpectedXmlCData)),
                XmlEvent::PI(_) | XmlEvent::Comment(_) | XmlEvent::Empty(_) => {
                    // skip
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs::File,
        io::{BufReader, Cursor},
    };

    use super::*;
    use crate::stream::Event::*;

    #[test]
    fn streaming_parser() {
        let reader = File::open("./tests/data/xml.plist").unwrap();
        let streaming_parser = XmlReader::new(BufReader::new(reader));
        let events: Result<Vec<_>, _> = streaming_parser.collect();

        let comparison = &[
            StartDictionary(None),
            String("Author".into()),
            String("William Shakespeare".into()),
            String("Lines".into()),
            StartArray(None),
            String("It is a tale told by an idiot,     ".into()),
            String("Full of sound and fury, signifying nothing.".into()),
            EndCollection,
            String("Death".into()),
            Integer(1564.into()),
            String("Height".into()),
            Real(1.60),
            String("Data".into()),
            Data(vec![0, 0, 0, 190, 0, 0, 0, 3, 0, 0, 0, 30, 0, 0, 0].into()),
            String("Birthdate".into()),
            Date(super::Date::from_xml_format("1981-05-16T11:32:06Z").unwrap()),
            String("Blank".into()),
            String("".into()),
            String("BiggestNumber".into()),
            Integer(18446744073709551615u64.into()),
            String("SmallestNumber".into()),
            Integer((-9223372036854775808i64).into()),
            String("HexademicalNumber".into()),
            Integer(0xdead_beef_u64.into()),
            String("IsTrue".into()),
            Boolean(true),
            String("IsNotFalse".into()),
            Boolean(false),
            String("Pets".into()),
            String("A cat & a dog.".into()),
            EndCollection,
        ];

        assert_eq!(events.unwrap(), comparison);
    }

    #[test]
    fn cdata_in_key_and_string_accepted() {
        let xml = r#"
            <?xml version="1.0" encoding="UTF-8"?>
            <plist version="1.0">
            <dict>
                <key><![CDATA[k]]></key>
                <string>a<![CDATA[<b>&]]>c</string>
            </dict>
            </plist>
        "#;
        let events: Result<Vec<_>, _> = XmlReader::new(Cursor::new(xml)).collect();

        assert_eq!(
            events.unwrap(),
            vec![
                StartDictionary(None),
                String("k".into()),
                String("a<b>&c".into()),
                EndCollection,
            ]
        );
    }

    /// Asserts that the whole XML document `xml` fails to parse because of CDATA.
    fn assert_cdata_rejected(xml: &str) {
        let events: Result<Vec<_>, _> = XmlReader::new(Cursor::new(xml)).collect();
        let err = events.expect_err("CDATA should be rejected");

        assert!(
            matches!(err.kind(), ErrorKind::UnexpectedXmlCData),
            "{xml}: {err:?}"
        );
    }

    /// Asserts that a plist whose root element is `element` fails to parse because of CDATA.
    fn assert_cdata_in_plist_rejected(element: &str) {
        assert_cdata_rejected(&format!(
            r#"
            <?xml version="1.0" encoding="UTF-8"?>
            <plist version="1.0">
            {element}
            </plist>
            "#
        ));
    }

    #[test]
    fn cdata_before_plist_rejected() {
        assert_cdata_rejected(
            r#"
            <?xml version="1.0" encoding="UTF-8"?>
            <![CDATA[x]]>
            <plist version="1.0">
            <string>a</string>
            </plist>
            "#,
        );
    }

    #[test]
    fn cdata_in_plist_rejected() {
        assert_cdata_in_plist_rejected("<![CDATA[x]]><string>a</string>");
        assert_cdata_in_plist_rejected("<![CDATA[]]><string>a</string>");
        assert_cdata_in_plist_rejected("<string>a</string><![CDATA[x]]>");
    }

    #[test]
    fn cdata_in_array_rejected() {
        assert_cdata_in_plist_rejected("<array><![CDATA[x]]><string>a</string></array>");
        assert_cdata_in_plist_rejected("<array><string>a</string><![CDATA[x]]></array>");
        assert_cdata_in_plist_rejected("<array><![CDATA[x]]></array>");
        assert_cdata_in_plist_rejected("<array><![CDATA[ ]]></array>");
        assert_cdata_in_plist_rejected("<array><array><![CDATA[x]]></array></array>");
    }

    #[test]
    fn cdata_in_dict_rejected() {
        assert_cdata_in_plist_rejected("<dict><![CDATA[x]]><key>k</key><string>v</string></dict>");
        assert_cdata_in_plist_rejected("<dict><key>k</key><![CDATA[x]]><string>v</string></dict>");
        assert_cdata_in_plist_rejected("<dict><key>k</key><string>v</string><![CDATA[x]]></dict>");
        assert_cdata_in_plist_rejected("<dict><![CDATA[]]></dict>");
    }

    #[test]
    fn cdata_in_true_and_false_rejected() {
        assert_cdata_in_plist_rejected("<true><![CDATA[x]]></true>");
        assert_cdata_in_plist_rejected("<true><![CDATA[]]></true>");
        assert_cdata_in_plist_rejected("<false><![CDATA[x]]></false>");
        assert_cdata_in_plist_rejected("<false><![CDATA[]]></false>");
    }

    #[test]
    fn cdata_in_data_rejected() {
        assert_cdata_in_plist_rejected("<data><![CDATA[AAEC]]></data>");
        assert_cdata_in_plist_rejected("<data>AAEC<![CDATA[AwQF]]></data>");
        assert_cdata_in_plist_rejected("<data>AAEC<![CDATA[]]></data>");
    }

    #[test]
    fn cdata_in_date_rejected() {
        assert_cdata_in_plist_rejected("<date><![CDATA[2020-01-01T00:00:00Z]]></date>");
        assert_cdata_in_plist_rejected("<date>2020-01-01<![CDATA[T00:00:00Z]]></date>");
        assert_cdata_in_plist_rejected("<date>2020-01-01T00:00:00Z<![CDATA[]]></date>");
    }

    #[test]
    fn cdata_in_integer_rejected() {
        assert_cdata_in_plist_rejected("<integer><![CDATA[42]]></integer>");
        assert_cdata_in_plist_rejected("<integer>4<![CDATA[2]]></integer>");
        assert_cdata_in_plist_rejected("<integer>42<![CDATA[]]></integer>");
    }

    #[test]
    fn cdata_in_real_rejected() {
        assert_cdata_in_plist_rejected("<real><![CDATA[1.5]]></real>");
        assert_cdata_in_plist_rejected("<real>1<![CDATA[.5]]></real>");
        assert_cdata_in_plist_rejected("<real>1.5<![CDATA[]]></real>");
    }

    #[test]
    fn predefined_and_numeric_entities_accepted() {
        let xml = r#"
            <?xml version="1.0" encoding="UTF-8"?>
            <plist version="1.0">
            <string>&amp;&lt;&gt;&quot;&apos;&#65;&#x41;</string>
            </plist>
        "#;
        let events: Result<Vec<_>, _> = XmlReader::new(Cursor::new(xml)).collect();

        assert_eq!(events.unwrap(), vec![String("&<>\"'AA".into())]);
    }

    /// Asserts that a plist whose root element is `element` fails to parse because of invalid XML
    /// syntax.
    fn assert_invalid_xml_syntax(element: &str) {
        let xml = format!(
            r#"
            <?xml version="1.0" encoding="UTF-8"?>
            <plist version="1.0">
            {element}
            </plist>
            "#
        );
        let events: Result<Vec<_>, _> = XmlReader::new(Cursor::new(xml)).collect();
        let err = events.expect_err("invalid entity should be rejected");

        assert!(
            matches!(err.kind(), ErrorKind::InvalidXmlSyntax),
            "{element}: {err:?}"
        );
    }

    #[test]
    fn unknown_entity_rejected() {
        assert_invalid_xml_syntax("<string>a&foo;b</string>");
        assert_invalid_xml_syntax("<string>a&nbsp;b</string>");
        assert_invalid_xml_syntax("<string>a&AMP;b</string>");
        assert_invalid_xml_syntax("<string>a&;b</string>");
        assert_invalid_xml_syntax("<dict><key>a&foo;b</key><string>v</string></dict>");
        assert_invalid_xml_syntax("<data>AA&foo;EC</data>");
        assert_invalid_xml_syntax("<date>2020-01-01&foo;T00:00:00Z</date>");
        assert_invalid_xml_syntax("<integer>4&foo;2</integer>");
        assert_invalid_xml_syntax("<real>1&foo;.5</real>");
    }

    #[test]
    fn invalid_numeric_entity_rejected() {
        assert_invalid_xml_syntax("<string>a&#xZZ;b</string>");
        assert_invalid_xml_syntax("<string>a&#xD800;b</string>");
        assert_invalid_xml_syntax("<string>a&#x110000;b</string>");
    }

    #[test]
    fn bad_data() {
        let reader = File::open("./tests/data/xml_error.plist").unwrap();
        let streaming_parser = XmlReader::new(BufReader::new(reader));
        let events: Vec<_> = streaming_parser.collect();

        assert!(events.last().unwrap().is_err());
    }

    #[test]
    fn entity_error() {
        let reader = File::open("./tests/data/xml_entity_error.plist").unwrap();
        let streaming_parser = XmlReader::new(BufReader::new(reader));
        let events: Vec<_> = streaming_parser.collect();
        let event = events.last().unwrap();

        assert!(event.is_err());
        assert_eq!(
            event.as_ref().unwrap_err().to_string(),
            "UnexpectedXmlCharactersExpectedElement (offset 174)".to_string()
        );
    }
}
