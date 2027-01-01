//! XML as a tree that can be changed. What is not understood stays as it is.

use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub name: String,
    pub with: Vec<(String, String)>,
    pub text: String,
    pub kids: Vec<Node>,
}

impl Node {
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), ..Self::default() }
    }

    pub fn said(name: &str, text: &str) -> Self {
        Self { name: name.into(), text: text.into(), ..Self::default() }
    }

    pub fn holding(name: &str, kids: Vec<Node>) -> Self {
        Self { name: name.into(), kids, ..Self::default() }
    }

    pub fn kid(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.name == name)
    }

    /// The text of a kid, or nothing.
    pub fn of(&self, name: &str) -> &str {
        self.kid(name).map_or("", |k| k.text.as_str())
    }

    /// The kid, which is made if there is none.
    pub fn need(&mut self, name: &str) -> &mut Node {
        let at = self.kids.iter().position(|k| k.name == name).unwrap_or_else(|| {
            self.kids.push(Node::new(name));
            self.kids.len() - 1
        });
        &mut self.kids[at]
    }

    pub fn read(text: &str) -> Result<Self, String> {
        let bad = |e: &dyn std::fmt::Display| format!("the file could not be understood: {e}");
        let mut reader = Reader::from_str(text);
        let mut open: Vec<Node> = vec![Node::new("")];
        let start = |e: &BytesStart| -> Result<Node, String> {
            let mut node = Node::new(&String::from_utf8_lossy(e.name().as_ref()));
            for a in e.attributes() {
                let a = a.map_err(|e| bad(&e))?;
                let value = a.unescape_value().map_err(|e| bad(&e))?;
                node.with.push((String::from_utf8_lossy(a.key.as_ref()).into_owned(), value.into_owned()));
            }
            Ok(node)
        };
        loop {
            match reader.read_event().map_err(|e| bad(&e))? {
                Event::Start(e) => open.push(start(&e)?),
                Event::Empty(e) => {
                    let node = start(&e)?;
                    if let Some(parent) = open.last_mut() {
                        parent.kids.push(node);
                    }
                }
                Event::Text(t) => {
                    if let Some(node) = open.last_mut() {
                        node.text.push_str(&t.unescape().map_err(|e| bad(&e))?);
                    }
                }
                Event::CData(t) => {
                    if let Some(node) = open.last_mut() {
                        node.text.push_str(&String::from_utf8_lossy(&t));
                    }
                }
                Event::End(_) => {
                    let mut node = open.pop().ok_or("the file is broken")?;
                    // The space between two elements says nothing.
                    if !node.kids.is_empty() {
                        node.text.clear();
                    }
                    open.last_mut().ok_or("the file is broken")?.kids.push(node);
                }
                Event::Eof => break,
                _ => {}
            }
        }
        match open.pop() {
            Some(mut all) if open.is_empty() && all.kids.len() == 1 => Ok(all.kids.remove(0)),
            _ => Err("the file is broken".into()),
        }
    }

    pub fn write(&self) -> Result<Vec<u8>, String> {
        let mut out = Writer::new(Vec::new());
        out.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), Some("yes")))).map_err(|e| e.to_string())?;
        self.put(&mut out).map_err(|e| e.to_string())?;
        Ok(out.into_inner())
    }

    fn put(&self, out: &mut Writer<Vec<u8>>) -> std::io::Result<()> {
        let mut start = BytesStart::new(self.name.as_str());
        for (key, value) in &self.with {
            start.push_attribute((key.as_str(), value.as_str()));
        }
        if self.text.is_empty() && self.kids.is_empty() {
            return out.write_event(Event::Empty(start));
        }
        out.write_event(Event::Start(start))?;
        if !self.text.is_empty() {
            out.write_event(Event::Text(BytesText::new(&self.text)))?;
        }
        for kid in &self.kids {
            kid.put(out)?;
        }
        out.write_event(Event::End(BytesEnd::new(self.name.as_str())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let text = "<?xml version=\"1.0\"?>\n<A>\n  <B x=\"1 &amp; 2\">a &lt;b&gt; \u{e4}\n c</B>\n  <C/>\n  <D></D>\n</A>";
        let tree = Node::read(text).unwrap();
        assert_eq!(tree.of("B"), "a <b> \u{e4}\n c");
        assert_eq!(tree.kid("B").unwrap().with, [("x".to_string(), "1 & 2".to_string())]);
        let again = Node::read(std::str::from_utf8(&tree.write().unwrap()).unwrap()).unwrap();
        assert_eq!(again, tree);
        assert!(Node::read("<A><B></A>").is_err() && Node::read("").is_err());
    }
}
