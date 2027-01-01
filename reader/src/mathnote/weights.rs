//! Loads the trained numbers from a safetensors file: 8 bytes of header length,
//! a JSON header that says where each table is, then the raw numbers,
//! of 32 or 16 bits each. Calculating is always done with 32 bits.

use std::collections::HashMap;

use serde_json::Value;

/// A table of numbers. Rows are stored one after another.
#[derive(Debug, Clone)]
pub struct Tensor {
    pub shape: Vec<usize>,
    pub data: Vec<f32>,
}

impl Tensor {
    /// The numbers per row, for a table with rows.
    pub fn width(&self) -> usize {
        *self.shape.last().expect("a table has a shape")
    }

    pub fn row(&self, i: usize) -> &[f32] {
        let w = self.width();
        &self.data[i * w..(i + 1) * w]
    }
}

pub struct Weights {
    tensors: HashMap<String, Tensor>,
    pub metadata: HashMap<String, String>,
}

impl Weights {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let head = bytes.get(..8).ok_or("the weights file is cut short")?;
        let len = u64::from_le_bytes(head.try_into().expect("8 bytes"));
        let end = usize::try_from(len).ok().and_then(|n| n.checked_add(8)).ok_or("bad header length")?;
        let header: Value = serde_json::from_slice(bytes.get(8..end).ok_or("the weights file is cut short")?)
            .map_err(|e| format!("bad weights header: {e}"))?;
        let body = &bytes[end..];

        let mut tensors = HashMap::new();
        let mut metadata = HashMap::new();
        for (name, info) in header.as_object().ok_or("bad weights header")? {
            if name == "__metadata__" {
                for (k, v) in info.as_object().ok_or("bad metadata")? {
                    metadata.insert(k.clone(), v.as_str().ok_or("bad metadata")?.to_string());
                }
                continue;
            }
            let bad = || format!("bad table {name}");
            let bytes_each: usize = match info["dtype"].as_str() {
                Some("F32") => 4,
                Some("F16") => 2,
                _ => return Err(format!("{name} is not 32-bit or 16-bit numbers")),
            };
            let numbers = |v: &Value| -> Option<Vec<usize>> {
                v.as_array()?.iter().map(|n| usize::try_from(n.as_u64()?).ok()).collect()
            };
            let shape = numbers(&info["shape"]).ok_or_else(bad)?;
            let span = numbers(&info["data_offsets"]).filter(|s| s.len() == 2).ok_or_else(bad)?;
            let raw = body.get(span[0]..span[1]).ok_or_else(bad)?;
            let count = shape.iter().try_fold(bytes_each, |n, &d| n.checked_mul(d)).ok_or_else(bad)?;
            if raw.len() != count {
                return Err(bad());
            }
            let data: Vec<f32> = if bytes_each == 4 {
                raw.as_chunks().0.iter().map(|&b| f32::from_le_bytes(b)).collect()
            } else {
                raw.as_chunks().0.iter().map(|&b| widen(u16::from_le_bytes(b))).collect()
            };
            if !data.iter().all(|v| v.is_finite()) {
                return Err(bad());
            }
            tensors.insert(name.clone(), Tensor { shape, data });
        }
        Ok(Self { tensors, metadata })
    }

    /// Takes a table out, checking that it has the shape the code expects.
    pub fn take(&mut self, name: &str, shape: &[usize]) -> Result<Tensor, String> {
        let t = self.tensors.remove(name).ok_or_else(|| format!("the weights have no {name}"))?;
        if t.shape != shape {
            return Err(format!("{name} has shape {:?}, expected {shape:?}", t.shape));
        }
        Ok(t)
    }

    /// Gives a table another name, for a layer that looks for it under that name.
    /// Only Nibla's own reader needs this.
    #[allow(dead_code)]
    pub fn rename(&mut self, from: &str, to: &str, shape: &[usize]) -> Result<(), String> {
        let t = self.take(from, shape)?;
        self.tensors.insert(to.to_string(), t);
        Ok(())
    }
}

/// Turns a 16-bit number into the 32-bit number with exactly the same value.
fn widen(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exponent = u32::from(bits >> 10) & 31;
    let fraction = u32::from(bits) & 1023;
    let size = if exponent == 0 {
        // The smallest numbers count up in steps of 2^-24.
        fraction as f32 / 16_777_216.0
    } else if exponent == 31 {
        // Endless, or not a number.
        f32::from_bits(255 << 23 | fraction << 13)
    } else {
        // 32-bit exponents start 112 lower, and fractions have 13 more bits.
        f32::from_bits((exponent + 112) << 23 | fraction << 13)
    };
    f32::from_bits(size.to_bits() | sign)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(kind: &str, shape: &str, body: &[u8]) -> Vec<u8> {
        let header = format!(r#"{{"a":{{"dtype":"{kind}","shape":{shape},"data_offsets":[0,{}]}}}}"#, body.len());
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(header.as_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    fn halves(bits: &[u16]) -> Vec<u8> {
        let mut body = Vec::new();
        for number in bits {
            body.extend_from_slice(&number.to_le_bytes());
        }
        body
    }

    #[test]
    fn reads_16_bit_numbers() {
        // From the table of examples for half precision in IEEE 754.
        let bits = [0x3C00, 0xC000, 0x3555, 0x7BFF, 0x0400, 0x03FF, 0x0001, 0x8000];
        let expected = [1.0, -2.0, 0.333_251_95, 65504.0, 6.103_515_6e-5, 6.097_555e-5, 5.960_464_5e-8, -0.0];
        let mut weights = Weights::parse(&file("F16", "[2,4]", &halves(&bits))).unwrap();
        let found = weights.take("a", &[2, 4]).unwrap().data;
        assert_eq!(found, expected);
        assert!(found[7].is_sign_negative());
    }

    #[test]
    fn refuses_16_bit_tables_that_are_broken() {
        for bits in [0x7C00, 0xFC00, 0x7E00] {
            assert!(Weights::parse(&file("F16", "[1]", &halves(&[bits]))).is_err(), "{bits:x}");
        }
        // Too short, too long, and half a number.
        for body in [&[0u8; 2][..], &[0; 6], &[0; 3]] {
            assert!(Weights::parse(&file("F16", "[2]", body)).is_err());
        }
        assert!(Weights::parse(&file("F64", "[1]", &[0; 8])).is_err());
        assert!(Weights::parse(&file("BF16", "[1]", &[0; 2])).is_err());
    }

    #[test]
    fn a_renamed_table_keeps_its_numbers() {
        let mut weights = Weights::parse(&file("F16", "[2]", &halves(&[0x3C00, 0xC000]))).unwrap();
        assert!(weights.rename("a", "b", &[3]).unwrap_err().starts_with("a has shape [2]"));
        let mut weights = Weights::parse(&file("F16", "[2]", &halves(&[0x3C00, 0xC000]))).unwrap();
        weights.rename("a", "b", &[2]).unwrap();
        assert_eq!(weights.take("b", &[2]).unwrap().data, [1.0, -2.0]);
        assert!(weights.rename("a", "c", &[2]).is_err());
    }
}
