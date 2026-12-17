//! Local ranking for recent choices. Keep samples in timestamp order and bound replay cost.
use super::{valid_reaction, Block, ChoiceSample, Schedule};
use std::collections::HashMap;
const LIMIT: usize = 384;

fn replay(samples: &[&ChoiceSample], days: f64) -> (HashMap<String, f64>, f64, usize) {
    let mut scores = HashMap::new();
    let mut last = samples.first().map_or(0, |s| s.at);
    let mut reward = 0.;
    let mut repeats = 0;
    for entry in samples {
        let decay = 2_f64.powf((last - entry.at) as f64 / (days * 86_400_000.));
        let previous = scores.get(&entry.name).copied();
        let own = previous.unwrap_or(0.) * decay;
        let mut rank = 1;
        for score in scores.values_mut() {
            *score *= decay;
            if *score > own {
                rank += 1;
            }
        }
        if previous.is_some() {
            reward += 1. / rank as f64;
            repeats += 1;
        }
        scores.insert(entry.name.clone(), own + 1.);
        last = entry.at;
    }
    (scores, reward, repeats)
}
pub fn popularity(samples: &[ChoiceSample]) -> HashMap<String, f64> {
    let mut ordered: Vec<_> = samples.iter().collect();
    ordered.sort_by_key(|s| s.at);
    let recent = &ordered[ordered.len().saturating_sub(LIMIT)..];
    let (mut best, reward, repeats) = replay(recent, 28.);
    if repeats >= 12 {
        let mut threshold = reward + repeats as f64 * 0.04;
        for days in [14., 56.] {
            let (candidate, score, _) = replay(recent, days);
            if score > threshold {
                best = candidate;
                threshold = score;
            }
        }
    }
    best
}
impl Schedule {
    pub fn react(&mut self, mut block: Block, emoji: &str, at: i64) -> Result<(), &'static str> {
        if !valid_reaction(emoji) || at < 0 {
            return Err("Invalid reaction.");
        }
        if block.profile.reaction.as_deref() == Some(emoji) {
            block.profile.reaction = None;
        } else {
            block.profile.reaction = Some(emoji.into());
            self.reaction_choices.push(ChoiceSample {
                name: emoji.into(),
                at,
            });
            self.reaction_choices
                .drain(..self.reaction_choices.len().saturating_sub(LIMIT));
        }
        self.put(block);
        Ok(())
    }
    pub fn recent_reactions(&self) -> Vec<&str> {
        let mut items = Vec::new();
        for entry in self.reaction_choices.iter().rev() {
            if !items.contains(&entry.name.as_str()) {
                items.push(entry.name.as_str());
            }
            if items.len() == 8 {
                break;
            }
        }
        items
    }
    pub fn ranked_reactions(&self) -> Vec<&str> {
        let scores = popularity(&self.reaction_choices);
        let mut options = vec!["👍", "😊", "😐", "😣", "😴", "❌"];
        for entry in self.reaction_choices.iter().rev().take(LIMIT).rev() {
            if !options.contains(&entry.name.as_str()) {
                options.push(&entry.name);
            }
        }
        let score = |name: &str| scores.get(name).copied().unwrap_or_default();
        options.sort_by(|a, b| score(b).total_cmp(&score(a)));
        options.truncate(6);
        options
    }
}
#[cfg(test)]
#[test]
fn ranking_adapts_to_a_sustained_change() {
    let sample = |name: &str, day: i64| ChoiceSample {
        name: name.to_owned(),
        at: day * 86_400_000,
    };
    let mut choices: Vec<_> = (0..22).map(|n| sample("lunch", n)).collect();
    choices.extend((50..64).map(|n| sample("reading", n)));
    let scores = popularity(&choices);
    assert!(scores["reading"] > scores["lunch"]);
}
