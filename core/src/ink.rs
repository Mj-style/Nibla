//! Turns pen movement into the shared stroke format and back.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{Entry, Error, Result};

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
/// To change a saved stroke, use [`Entry::with`], which keeps fields from a newer Nibla.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stroke {
    pub id: Uuid,
    pub tool: String,
    pub color: String,
    pub width: i64,
    pub dash: String,
    pub start: u64,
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
        let hex = |c: char| matches!(c, '0'..='9' | 'a'..='f');
        if self.color.len() != 9 || !self.color.starts_with('#') || !self.color[1..].chars().all(hex) {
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
