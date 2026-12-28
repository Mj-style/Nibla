//! Loads the trained numbers from a safetensors file: 8 bytes of header length,
//! a JSON header that says where each table is, then the raw 32-bit numbers.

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
            if info["dtype"] != "F32" {
                return Err(format!("{name} is not 32-bit numbers"));
            }
            let numbers = |v: &Value| -> Option<Vec<usize>> {
                v.as_array()?.iter().map(|n| usize::try_from(n.as_u64()?).ok()).collect()
            };
            let shape = numbers(&info["shape"]).ok_or_else(bad)?;
            let span = numbers(&info["data_offsets"]).filter(|s| s.len() == 2).ok_or_else(bad)?;
            let raw = body.get(span[0]..span[1]).ok_or_else(bad)?;
            let count = shape.iter().try_fold(4usize, |n, &d| n.checked_mul(d)).ok_or_else(bad)?;
            if raw.len() != count {
                return Err(bad());
            }
            let data: Vec<f32> = raw.as_chunks().0.iter().map(|&b| f32::from_le_bytes(b)).collect();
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
}
