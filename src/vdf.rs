//! Valve's own kind of file: names and values in quotes, and braces around what belongs together. From Tidy, but this only reads.

use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// Where its value is in the text, without the quotes.
    Value(Range<usize>),
    Block(Vec<Pair>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub name: String,
    pub item: Item,
}

#[derive(Clone, Copy)]
enum Token {
    Text(usize, usize),
    Open,
    Close,
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn next(&mut self) -> Option<Token> {
        let bytes = self.text.as_bytes();
        loop {
            match bytes.get(self.at)? {
                b'/' if bytes.get(self.at + 1) == Some(&b'/') => {
                    while bytes.get(self.at).is_some_and(|b| *b != b'\n') {
                        self.at += 1;
                    }
                }
                b'"' => {
                    let start = self.at + 1;
                    let mut end = start;
                    while *bytes.get(end)? != b'"' {
                        end += if bytes[end] == b'\\' { 2 } else { 1 };
                    }
                    self.at = end + 1;
                    return Some(Token::Text(start, end));
                }
                b'{' | b'}' => {
                    self.at += 1;
                    return Some(if bytes[self.at - 1] == b'{' { Token::Open } else { Token::Close });
                }
                _ => self.at += 1,
            }
        }
    }

    /// Up to its closing brace. The outermost has none.
    fn block(&mut self, depth: usize) -> Option<Vec<Pair>> {
        let mut pairs = Vec::new();
        loop {
            let name = match self.next() {
                // Out of text, and not halfway through a name.
                None if depth == 0 && self.at >= self.text.len() => return Some(pairs),
                Some(Token::Close) if depth > 0 => return Some(pairs),
                Some(Token::Text(from, to)) => self.text.get(from..to)?.to_owned(),
                _ => return None,
            };
            let item = match self.next()? {
                Token::Text(from, to) => Item::Value(from..to),
                Token::Open if depth < 64 => Item::Block(self.block(depth + 1)?),
                _ => return None,
            };
            pairs.push(Pair { name, item });
        }
    }
}

/// None if it isn't whole.
pub fn read(text: &str) -> Option<Vec<Pair>> {
    Reader { text, at: 0 }.block(0)
}

/// Names count as the same whichever way they're written, as they do for Steam.
fn find<'a>(pairs: &'a [Pair], path: &[&str]) -> Option<&'a Item> {
    let (first, rest) = path.split_first()?;
    let item = &pairs.iter().find(|pair| pair.name.eq_ignore_ascii_case(first))?.item;
    match (rest, item) {
        ([], _) => Some(item),
        (_, Item::Block(inside)) => find(inside, rest),
        _ => None,
    }
}

pub fn block<'a>(pairs: &'a [Pair], path: &[&str]) -> &'a [Pair] {
    match find(pairs, path) {
        Some(Item::Block(inside)) => inside,
        _ => &[],
    }
}

pub fn value(text: &str, pairs: &[Pair], path: &[&str]) -> Option<String> {
    match find(pairs, path)? {
        Item::Value(at) => Some(plain(&text[at.clone()])),
        Item::Block(_) => None,
    }
}

fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => match letters.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => {}
            },
            letter => out.push(letter),
        }
    }
    out
}
