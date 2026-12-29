//! What is kept in the locked folder, once it is open. The locking is elsewhere.
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub name: String,
    pub text: String,
}

/// Which items have every word of the query in their name. Never by what is secret.
pub fn find(items: &[Item], query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let fits = |i: &Item| {
        let name = i.name.to_lowercase();
        words.iter().all(|w| name.contains(w))
    };
    (0..items.len()).filter(|i| fits(&items[*i])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_by_name_alone() {
        let items = [Item { name: "OpenAI key".into(), text: "sk-1".into() }, Item { name: "Wifi".into(), text: "open".into() }];
        assert_eq!(find(&items, "open"), [0]);
        assert_eq!(find(&items, ""), [0, 1]);
    }
}
