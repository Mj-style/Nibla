//! Turns pen movement into the shared stroke format and back.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;
use uuid::Uuid;

use crate::{Entry, Error, Result, page};

/// What was measured at each point. `formats/README.md` gives the units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    X,
    Y,
    T,
    Force,
    Altitude,
    Azimuth,
    Roll,
    Width,
}

impl Channel {
    fn limits(self) -> (i64, i64) {
        match self {
            Channel::X | Channel::Y => (-1_000_000_000, 1_000_000_000),
            Channel::T => (0, 9_007_199_254_740_991),
            Channel::Force => (0, 1000),
            Channel::Altitude => (0, 90),
            Channel::Azimuth => (0, 359),
            Channel::Roll => (-180, 180),
            Channel::Width => (0, 1_000_000_000),
        }
    }
}

/// One mark of the pen, with plain values in `points`. They're saved as differences.
///
/// To change a saved stroke, read it with [`Stroke::from_entry`] and write it back
/// with [`Stroke::update`], which keeps what a newer Nibla added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stroke {
    pub id: Uuid,
    pub tool: String,
    pub color: String,
    #[serde(deserialize_with = "whole_number")]
    pub width: i64,
    pub dash: String,
    #[serde(deserialize_with = "whole_number")]
    pub start: u64,
    #[serde(deserialize_with = "known_channels")]
    pub points: BTreeMap<Channel, Vec<i64>>,
}

impl Stroke {
    /// The stroke as an item for a page.
    pub fn to_entry(&self) -> Result<Entry> {
        self.check()?;
        let mut saved = self.clone();
        for values in saved.points.values_mut() {
            for i in (1..values.len()).rev() {
                values[i] -= values[i - 1];
            }
        }
        Entry::parse(&serde_json::to_string(&saved)?)?.with("kind", "\"stroke\"")
    }

    /// The saved stroke `old` with this one's values. Fields this version doesn't know
    /// are kept. So are unknown channels, unless the number of points has changed.
    pub fn update(&self, old: &Entry) -> Result<Entry> {
        let before = Stroke::from_entry(old)?;
        if before.id != self.id {
            return Err(Error::Broken(format!("stroke {} can't replace stroke {}", self.id, before.id)));
        }
        let mut new = page::fields(self.to_entry()?.json())?;
        let mut merged = page::fields(old.json())?;
        if before.points[&Channel::X].len() == self.points[&Channel::X].len() {
            let mut points = page::fields(&merged["points"])?;
            points.retain(|name, _| channel(name).is_none());
            points.extend(page::fields(&new["points"])?);
            new.insert("points".into(), page::write(&points));
        }
        merged.extend(new);
        Entry::parse(&page::write(&merged))
    }

    pub fn from_entry(entry: &Entry) -> Result<Stroke> {
        let mut stroke: Stroke = serde_json::from_str(entry.json())?;
        for (channel, values) in &mut stroke.points {
            for i in 1..values.len() {
                let sum = values[i].checked_add(values[i - 1]);
                values[i] = sum.ok_or_else(|| Error::Broken(format!("{channel:?} runs out of range")))?;
            }
        }
        stroke.check()?;
        Ok(stroke)
    }

    fn check(&self) -> Result<()> {
        let broken = |why: String| Err(Error::Broken(format!("stroke {}: {why}", self.id)));
        if !["pen", "highlighter"].contains(&self.tool.as_str()) {
            return broken(format!("unknown tool {}", self.tool));
        }
        if !["solid", "dashed", "dotted", "dashdot"].contains(&self.dash.as_str()) {
            return broken(format!("unknown dash {}", self.dash));
        }
        if !is_color(&self.color) {
            return broken(format!("color {} is not #rrggbbaa", self.color));
        }
        if !(1..=1_000_000_000).contains(&self.width) {
            return broken(format!("width {} is out of range", self.width));
        }
        if self.start > 9_007_199_254_740_991 {
            return broken("start is out of range".into());
        }
        let [Some(x), Some(_), Some(t)] = [Channel::X, Channel::Y, Channel::T].map(|c| self.points.get(&c)) else {
            return broken("x, y and t are required".into());
        };
        if x.is_empty() {
            return broken("it has no points".into());
        }
        for (channel, values) in &self.points {
            let (low, high) = channel.limits();
            if values.len() != x.len() {
                return broken(format!("{channel:?} has a different number of points from X"));
            }
            if values.iter().any(|v| !(low..=high).contains(v)) {
                return broken(format!("{channel:?} goes outside {low} to {high}"));
            }
        }
        if t[0] != 0 || !t.is_sorted() {
            return broken("time must start at 0 and never go back".into());
        }
        Ok(())
    }
}

/// True for `#rrggbbaa` in lowercase, the only way the format writes a color.
pub(crate) fn is_color(text: &str) -> bool {
    text.len() == 9 && text.starts_with('#') && text[1..].chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

fn channel(name: &str) -> Option<Channel> {
    serde_json::from_value(name.into()).ok()
}

/// Skips channels from a newer Nibla, so its strokes can still be drawn.
fn known_channels<'de, D: Deserializer<'de>>(json: D) -> std::result::Result<BTreeMap<Channel, Vec<i64>>, D::Error> {
    let all = page::fields(<&RawValue>::deserialize(json)?.get()).map_err(reason)?;
    let known = all.into_iter().filter_map(|(name, values)| Some((channel(&name)?, values)));
    known.map(|(channel, values)| Ok((channel, whole_numbers(&values).map_err(reason)?))).collect()
}

/// Passes an error on through serde. Only the reason, because the whole error is wrapped
/// again later, and would say twice that the page isn't valid.
fn reason<E: serde::de::Error>(error: Error) -> E {
    match error {
        Error::Broken(why) => E::custom(why),
        other => E::custom(other),
    }
}

/// Reads a number such as 140, 140.0 or 1.4e2.
fn whole_number<'de, D: Deserializer<'de>, N: TryFrom<i128>>(json: D) -> std::result::Result<N, D::Error> {
    parse_whole(<&RawValue>::deserialize(json)?.get()).map_err(reason)
}

fn parse_whole<N: TryFrom<i128>>(json: &str) -> Result<N> {
    let number = page::whole(json).and_then(|number| N::try_from(number).ok());
    number.ok_or_else(|| Error::Broken(format!("{json} is not a whole number in range")))
}

fn whole_numbers(json: &str) -> Result<Vec<i64>> {
    // Nibla writes plain numbers, and this reads those fastest.
    if let Ok(plain) = serde_json::from_str::<Vec<i64>>(json) {
        return Ok(plain);
    }
    let mut numbers = vec![];
    for number in serde_json::from_str::<Vec<&RawValue>>(json)? {
        numbers.push(parse_whole(number.get())?);
    }
    Ok(numbers)
}
