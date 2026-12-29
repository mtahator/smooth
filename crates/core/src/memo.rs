//! Notes that belong to nothing: each a piece of Markdown, named by its first line.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memo {
    pub id: u64,
    pub text: String,
    /// When it was last written in, local seconds.
    pub at: i64,
}

impl Memo {
    pub fn title(&self) -> &str {
        self.text.lines().map(|l| l.trim().trim_start_matches(['#', '-', '*', '>']).trim()).find(|l| !l.is_empty()).unwrap_or("")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memos {
    pub items: Vec<Memo>,
    pub last: u64,
}

impl Memos {
    pub fn add(&mut self, text: &str, now: i64) -> u64 {
        self.last += 1;
        self.items.push(Memo { id: self.last, text: text.to_string(), at: now });
        self.last
    }
    pub fn get(&self, id: u64) -> Option<&Memo> {
        self.items.iter().find(|m| m.id == id)
    }
    /// True when something changed.
    pub fn set(&mut self, id: u64, text: &str, now: i64) -> bool {
        match self.items.iter_mut().find(|m| m.id == id && m.text != text) {
            Some(m) => {
                (m.text, m.at) = (text.to_string(), now);
                true
            }
            None => false,
        }
    }
    pub fn remove(&mut self, id: u64) {
        self.items.retain(|m| m.id != id);
    }
    /// The latest written first.
    pub fn listed(&self) -> Vec<&Memo> {
        let mut v: Vec<&Memo> = self.items.iter().collect();
        v.sort_by_key(|m| (std::cmp::Reverse(m.at), std::cmp::Reverse(m.id)));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_by_the_first_line() {
        let mut m = Memos::default();
        let a = m.add("\n## Ideas\nmore", 1);
        m.add("", 2);
        assert_eq!(m.get(a).map(Memo::title), Some("Ideas"));
        assert!(m.set(a, "new", 3) && !m.set(a, "new", 4));
        assert_eq!(m.listed()[0].id, a);
    }
}
