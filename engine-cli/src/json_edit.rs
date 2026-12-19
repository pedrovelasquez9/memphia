//! Small edits in JSON files that belong to other programs. The rest stays byte for byte.
use crate::Result;
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use serde_json::{Value, value::RawValue};
use std::{fmt, ops::Range};

struct Members<'a>(Vec<(String, &'a RawValue)>);
impl<'de: 'a, 'a> Deserialize<'de> for Members<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Ordered;
        impl<'de> Visitor<'de> for Ordered {
            type Value = Members<'de>;
            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut members = vec![];
                while let Some(member) = map.next_entry()? {
                    members.push(member);
                }
                Ok(Members(members))
            }
        }
        deserializer.deserialize_map(Ordered)
    }
}

/// The message of the parser could repeat a value of the file, so it is not used.
fn read<'a, T: Deserialize<'a>>(text: &'a str) -> Result<T> {
    serde_json::from_str(text)
        .map_err(|_| say!("Unexpected JSON structure", "Estructura JSON inesperada").into())
}

#[derive(Clone)]
pub struct Document {
    text: String,
}

impl Document {
    pub fn parse(text: Option<&str>) -> Result<Self> {
        let text = text.filter(|text| !text.trim().is_empty());
        let document = Self {
            text: text.unwrap_or("{}\n").to_owned(),
        };
        read::<Members>(&document.text)?;
        Ok(document)
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.members(0..self.text.len())?.is_empty())
    }

    /// Names inside the object at this path, in file order.
    pub fn names(&self, path: &[&str]) -> Result<Vec<String>> {
        Ok(match self.find(path)? {
            Some(object) => self.members(object)?.into_iter().map(|m| m.0).collect(),
            None => vec![],
        })
    }
    /// Elements of the array at this path. A missing array has none.
    pub fn elements(&self, path: &[&str]) -> Result<Vec<Value>> {
        Ok(match self.find(path)? {
            Some(array) => read(&self.text[array])?,
            None => vec![],
        })
    }

    pub fn append(&mut self, path: &[&str], value: &Value) -> Result<()> {
        for depth in 0..path.len() {
            if self.find(&path[..=depth])?.is_some() {
                continue;
            }
            let empty = if depth + 1 == path.len() { "[]" } else { "{}" };
            let parent = self.find(&path[..depth])?.ok_or(say!(
                "Unexpected JSON structure",
                "Estructura JSON inesperada"
            ))?;
            let members = self.members(parent.clone())?;
            let ranges: Vec<_> = members.into_iter().map(|member| member.1).collect();
            let name = serde_json::to_string(path[depth])?;
            self.insert(parent, &ranges, &format!("{name}: {empty}"));
        }
        let array = self.find(path)?.ok_or(say!(
            "Unexpected JSON structure",
            "Estructura JSON inesperada"
        ))?;
        let ranges = self.items(array.clone())?;
        self.insert(array, &ranges, &serde_json::to_string_pretty(value)?);
        Ok(())
    }
    pub fn replace(&mut self, path: &[&str], index: usize, value: &Value) -> Result<()> {
        let array = self.find(path)?.ok_or(say!(
            "Unexpected JSON structure",
            "Estructura JSON inesperada"
        ))?;
        let range = self.items(array)?.remove(index);
        let rendered = self.indented(&serde_json::to_string_pretty(value)?, range.start);
        self.text.replace_range(range, &rendered);
        Ok(())
    }
    /// Also removes the containers that are left empty.
    pub fn remove(&mut self, path: &[&str], index: usize) -> Result<()> {
        let array = self.find(path)?.ok_or(say!(
            "Unexpected JSON structure",
            "Estructura JSON inesperada"
        ))?;
        let ranges = self.items(array.clone())?;
        let mut left = ranges.len() - 1;
        self.cut(array, &ranges, index);
        for depth in (0..path.len()).rev() {
            if left > 0 {
                break;
            }
            let parent = self.find(&path[..depth])?.ok_or(say!(
                "Unexpected JSON structure",
                "Estructura JSON inesperada"
            ))?;
            let members = self.members(parent.clone())?;
            let index = members
                .iter()
                .rposition(|member| member.0 == path[depth])
                .ok_or(say!(
                    "Unexpected JSON structure",
                    "Estructura JSON inesperada"
                ))?;
            let ranges: Vec<_> = members.into_iter().map(|member| member.1).collect();
            left = ranges.len() - 1;
            self.cut(parent, &ranges, index);
        }
        Ok(())
    }

    fn position(&self, value: &RawValue) -> Range<usize> {
        let start = value.get().as_ptr() as usize - self.text.as_ptr() as usize;
        start..start + value.get().len()
    }
    fn members(&self, object: Range<usize>) -> Result<Vec<(String, Range<usize>)>> {
        let members: Members = read(&self.text[object])?;
        Ok(members
            .0
            .into_iter()
            .map(|(name, value)| (name, self.position(value)))
            .collect())
    }
    fn items(&self, array: Range<usize>) -> Result<Vec<Range<usize>>> {
        let items: Vec<&RawValue> = read(&self.text[array])?;
        Ok(items.into_iter().map(|item| self.position(item)).collect())
    }
    /// Parsers keep the last of two equal names, so that one is edited.
    fn find(&self, path: &[&str]) -> Result<Option<Range<usize>>> {
        let root: &RawValue = read(&self.text)?;
        let mut found = self.position(root);
        for name in path {
            let mut members = self.members(found)?;
            match members.iter().rposition(|member| member.0 == *name) {
                Some(index) => found = members.remove(index).1,
                None => return Ok(None),
            }
        }
        Ok(Some(found))
    }

    fn indentation(&self, position: usize) -> &str {
        let line = self.text[..position].rfind('\n').map_or(0, |end| end + 1);
        let line = &self.text[line..position];
        &line[..line.len() - line.trim_start().len()]
    }
    fn newline(&self) -> &'static str {
        if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }
    fn indented(&self, rendered: &str, position: usize) -> String {
        let margin = format!("{}{}", self.newline(), self.indentation(position));
        rendered.replace('\n', &margin)
    }
    fn insert(&mut self, container: Range<usize>, ranges: &[Range<usize>], rendered: &str) {
        let newline = self.newline();
        if let Some(last) = ranges.last() {
            let margin = self.indentation(last.start);
            let addition = format!(",{newline}{margin}{}", self.indented(rendered, last.start));
            self.text.insert_str(last.end, &addition);
        } else {
            let margin = self.indentation(container.start);
            let body = self.indented(rendered, container.start);
            let body = body.replace(newline, &format!("{newline}  "));
            let content = format!("{newline}{margin}  {body}{newline}{margin}");
            self.text
                .replace_range(container.start + 1..container.end - 1, &content);
        }
    }
    fn cut(&mut self, container: Range<usize>, ranges: &[Range<usize>], index: usize) {
        let removed = if ranges.len() == 1 {
            container.start + 1..container.end - 1
        } else if index > 0 {
            ranges[index - 1].end..ranges[index].end
        } else {
            let after = ranges[0].end;
            let comma = self.text[after..].find(',').unwrap_or_default();
            container.start + 1..after + comma + 1
        };
        self.text.replace_range(removed, "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ORIGINAL: &str = "{\r\n  \"zeta\": 1.0,\r\n  \"hooks\": {\r\n    \"Stop\": [\r\n      {\"a\" : \"x, y\"}\r\n    ]\r\n  },\r\n  \"alfa\": \"\\u00e1\"\r\n}\r\n";

    #[test]
    fn adds_and_removes_without_touching_the_rest() {
        let mut document = Document::parse(Some(ORIGINAL)).unwrap();
        document
            .append(&["hooks", "Stop"], &json!({"b":[1]}))
            .unwrap();
        document
            .append(&["hooks", "Start"], &json!({"c":2}))
            .unwrap();
        document
            .append(&["permissions", "allow"], &json!("d"))
            .unwrap();
        let value: Value = serde_json::from_str(document.text()).unwrap();
        assert_eq!(value["hooks"]["Stop"], json!([{"a":"x, y"},{"b":[1]}]));
        assert_eq!(value["hooks"]["Start"], json!([{"c":2}]));
        assert_eq!(value["permissions"]["allow"], json!(["d"]));
        assert_eq!(document.names(&["hooks"]).unwrap(), ["Stop", "Start"]);
        assert!(document.text().contains("\"zeta\": 1.0,") && document.text().contains("\\u00e1"));
        document.remove(&["permissions", "allow"], 0).unwrap();
        document.remove(&["hooks", "Start"], 0).unwrap();
        document.remove(&["hooks", "Stop"], 1).unwrap();
        assert_eq!(document.text(), ORIGINAL);
    }

    #[test]
    fn first_and_only_elements_can_go() {
        let mut document = Document::parse(Some("{\"a\":[1, 2],\"b\":[3]}")).unwrap();
        document.replace(&["a"], 1, &json!([true])).unwrap();
        document.remove(&["a"], 0).unwrap();
        assert_eq!(document.elements(&["a"]).unwrap(), [json!([true])]);
        document.remove(&["a"], 0).unwrap();
        assert_eq!(document.text(), "{\"b\":[3]}");
        document.remove(&["b"], 0).unwrap();
        assert!(document.is_empty().unwrap());
    }

    #[test]
    fn starts_empty_and_refuses_other_formats() {
        let mut document = Document::parse(None).unwrap();
        document.append(&["a", "b"], &json!({"c":1})).unwrap();
        assert_eq!(
            document.text(),
            "{\n  \"a\": {\n    \"b\": [\n      {\n        \"c\": 1\n      }\n    ]\n  }\n}\n"
        );
        for other in ["[]", "{ // note\n}", "{\"a\":1,}"] {
            assert!(Document::parse(Some(other)).is_err());
        }
        let mut document = Document::parse(Some("{\"a\":{\"b\":1}}")).unwrap();
        assert!(document.append(&["a", "b"], &json!(1)).is_err());
        assert_eq!(document.text(), "{\"a\":{\"b\":1}}");
    }
}
