use serde::de::{DeserializeSeed, Error as _, MapAccess, SeqAccess, Visitor};
use std::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Limit {
    Input,
    Options,
    Structure,
    Nodes,
    Edges,
    Routing,
    Output,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    Code(super::Error),
    Limit(Limit),
}

impl From<super::Error> for Failure {
    fn from(error: super::Error) -> Self {
        Self::Code(error)
    }
}

impl Failure {
    pub(crate) fn code(self) -> super::Error {
        match self {
            Self::Code(error) => error,
            Self::Limit(_) => super::Error::ResourceLimit,
        }
    }
}

impl Limit {
    pub(crate) fn classify(self, error: super::Error) -> Failure {
        match error {
            super::Error::ResourceLimit => Failure::Limit(self),
            _ => error.into(),
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/generation_budget.rs"]
mod tests;

pub(super) fn validate(json: &str) -> Result<(), super::Error> {
    validate_remaining(json, &Cell::new(32_768))
}

pub(crate) fn validate_remaining(json: &str, remaining: &Cell<usize>) -> Result<(), super::Error> {
    let exceeded = Cell::new(false);
    let mut deserializer = serde_json::Deserializer::from_str(json.trim_start_matches('\u{feff}'));
    Seed {
        remaining,
        exceeded: &exceeded,
        depth: 0,
    }
    .deserialize(&mut deserializer)
    .and_then(|()| deserializer.end())
    .map_err(|_| {
        if exceeded.get() {
            super::Error::ResourceLimit
        } else {
            super::Error::InvalidJson
        }
    })
}

#[derive(Clone, Copy)]
struct Seed<'a> {
    remaining: &'a Cell<usize>,
    exceeded: &'a Cell<bool>,
    depth: usize,
}

impl<'de> DeserializeSeed<'de> for Seed<'_> {
    type Value = ();

    fn deserialize<D: serde::Deserializer<'de>>(mut self, deserializer: D) -> Result<(), D::Error> {
        if self.depth >= 64 || self.remaining.get() == 0 {
            self.exceeded.set(true);
            return Err(D::Error::custom("browser input structure budget exceeded"));
        }
        self.remaining.set(self.remaining.get() - 1);
        self.depth += 1;
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Seed<'_> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JSON")
    }
    fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E: serde::de::Error>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<(), A::Error> {
        while sequence.next_element_seed(self)?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while map.next_key_seed(self)?.is_some() {
            map.next_value_seed(self)?;
        }
        Ok(())
    }
}
