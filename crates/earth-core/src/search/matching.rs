use std::cmp::Reverse;

use super::{Entry, Found, SearchIndex, Word};

const EXACT: u8 = 0;
const START: u8 = 1;
const OTHER_WORDS: u8 = 2;

type Ranked = (u8, Reverse<u16>, u32);

pub fn normalize(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for letter in text.chars().flat_map(char::to_lowercase) {
        match letter {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => plain.push('a'),
            'ç' | 'č' | 'ć' => plain.push('c'),
            'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => plain.push('e'),
            'í' | 'ì' | 'î' | 'ï' | 'ī' | 'ı' => plain.push('i'),
            'ñ' | 'ń' | 'ň' => plain.push('n'),
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => plain.push('o'),
            'ú' | 'ù' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => plain.push('u'),
            'ý' | 'ÿ' => plain.push('y'),
            'š' | 'ś' | 'ş' | 'ș' => plain.push('s'),
            'ž' | 'ź' | 'ż' => plain.push('z'),
            'ť' | 'ţ' | 'ț' => plain.push('t'),
            'ł' => plain.push('l'),
            'đ' | 'ð' => plain.push('d'),
            'ğ' => plain.push('g'),
            'ř' => plain.push('r'),
            'ß' => plain.push_str("ss"),
            'æ' => plain.push_str("ae"),
            'œ' => plain.push_str("oe"),
            '\u{300}'..='\u{36f}' => {}
            other if other.is_alphanumeric() => plain.push(other),
            _ => {
                if !plain.is_empty() && !plain.ends_with(' ') {
                    plain.push(' ');
                }
            }
        }
    }
    plain.truncate(plain.trim_end().len());
    plain
}

pub(super) fn words(keys: &str) -> impl Iterator<Item = &str> {
    keys.split([' ', ';']).filter(|word| !word.is_empty())
}

fn starts_a_word(keys: &str, token: &str) -> bool {
    words(keys).any(|word| word.starts_with(token))
}

impl SearchIndex {
    pub fn find(&self, query: &str, limit: usize) -> Vec<Found> {
        let query = normalize(query);
        let tokens: Vec<&str> = query.split(' ').filter(|token| !token.is_empty()).collect();
        if tokens.is_empty() {
            return Vec::new();
        }
        let mut found = self.matches(&query, &tokens, limit);
        if let Some(shard) = self.shards.as_ref().and_then(|all| all.for_query(&query)) {
            found.extend(shard.matches(&query, &tokens, limit));
            found.sort_by_key(|(tier, score, _)| (*tier, *score));
            found.truncate(limit);
        }
        found.into_iter().map(|(_, _, place)| place).collect()
    }

    fn matches(
        &self,
        query: &str,
        tokens: &[&str],
        limit: usize,
    ) -> Vec<(u8, Reverse<u16>, Found)> {
        let Some(first) = tokens.first() else {
            return Vec::new();
        };
        let mut ranked = if tokens.len() == 1 {
            self.ranked_by_word(query, limit)
        } else {
            self.ranked_by_tier(first, query, tokens)
        };
        if ranked.len() > limit {
            ranked.select_nth_unstable(limit);
            ranked.truncate(limit);
        }
        ranked.sort_unstable();
        ranked
            .into_iter()
            .filter_map(|(tier, score, index)| {
                let place = self.found(&self.entries[index as usize])?;
                Some((tier, score, place))
            })
            .collect()
    }

    fn candidates(&self, words: &[Word]) -> Vec<u32> {
        let mut is_candidate = vec![false; self.entries.len()];
        for word in words {
            is_candidate[word.entry as usize] = true;
        }
        (0..)
            .zip(is_candidate)
            .filter_map(|(index, is_candidate)| is_candidate.then_some(index))
            .collect()
    }

    fn ranked(&self, tier: u8, index: u32) -> Ranked {
        (tier, Reverse(self.entries[index as usize].score), index)
    }

    fn ranked_by_tier(&self, first: &str, query: &str, tokens: &[&str]) -> Vec<Ranked> {
        self.candidates(self.words_starting_with(first))
            .into_iter()
            .filter_map(|index| {
                let tier = self.tier(&self.entries[index as usize], query, tokens)?;
                Some(self.ranked(tier, index))
            })
            .collect()
    }

    fn ranked_by_word(&self, token: &str, limit: usize) -> Vec<Ranked> {
        let words = self.words_starting_with(token);
        let whole = words.partition_point(|word| word.text.read(&self.text).len() == token.len());
        let has_key = |index: u32, accepts: &dyn Fn(&str) -> bool| {
            let keys = self.entries[index as usize].keys.read(&self.text);
            keys.split(';').any(accepts)
        };
        let mut ranked: Vec<Ranked> = self
            .candidates(&words[..whole])
            .into_iter()
            .filter(|index| has_key(*index, &|key| key == token))
            .map(|index| self.ranked(EXACT, index))
            .collect();
        let candidates = self.candidates(words);
        let is_start = |index: u32| has_key(index, &|key| key.starts_with(token) && key != token);
        for (tier, wants_start) in [(START, true), (OTHER_WORDS, false)] {
            let missing = limit.saturating_sub(ranked.len());
            let found: Vec<Ranked> = candidates
                .iter()
                .copied()
                .filter(|index| is_start(*index) == wants_start)
                .filter(|index| !has_key(*index, &|key| key == token))
                .take(missing)
                .map(|index| self.ranked(tier, index))
                .collect();
            ranked.extend(found);
        }
        ranked
    }

    fn words_starting_with(&self, token: &str) -> &[Word] {
        let text = |word: &Word| word.text.read(&self.text);
        let first = self.words.partition_point(|word| text(word) < token);
        let count = self.words[first..].partition_point(|word| text(word).starts_with(token));
        &self.words[first..first + count]
    }

    fn tier(&self, entry: &Entry, query: &str, tokens: &[&str]) -> Option<u8> {
        let keys = entry.keys.read(&self.text);
        let context = entry.context.read(&self.text);
        let is_match = tokens
            .iter()
            .skip(1)
            .all(|token| starts_a_word(keys, token) || starts_a_word(context, token));
        if !is_match {
            return None;
        }
        let in_context = |rest: &str| words(rest).all(|token| starts_a_word(context, token));
        let is_exact = keys.split(';').any(|key| {
            query
                .strip_prefix(key)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' ') && in_context(rest))
        });
        if is_exact {
            return Some(EXACT);
        }
        let heads = query
            .match_indices(' ')
            .map(|(end, _)| query.split_at(end))
            .chain([(query, "")]);
        let is_start = heads.into_iter().any(|(head, rest)| {
            keys.split(';').any(|key| key.starts_with(head)) && in_context(rest)
        });
        Some(if is_start { START } else { OTHER_WORDS })
    }
}
