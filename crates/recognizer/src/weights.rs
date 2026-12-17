//! Common safetensors checks and matrix packing for both CTC encoders.
use crate::{decode::Alphabet, Model};
use safetensors::tensor::Metadata;
use safetensors::{Dtype, SafeTensors};
use sha2::{Digest, Sha256};

const MAX_HEADER: usize = 1 << 16;
const MAX_DATA: usize = 64 << 20;

// A validated row-major matrix, or a column vector for a bias.
pub(crate) struct Tensor<'a> {
    data: &'a [u8],
    rows: usize,
    cols: usize,
}

impl Tensor<'_> {
    pub(crate) fn pack(&self) -> Vec<f32> {
        let mut packed = vec![0.; self.rows * self.cols];
        for (i, bytes) in self.data.chunks_exact(4).enumerate() {
            let at = (i % self.cols) * self.rows + i / self.cols;
            packed[at] = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        }
        packed
    }
}

pub(crate) struct Weights<'a> {
    header: Metadata,
    data: &'a [u8],
    pub alphabet: Alphabet,
    pub model: Model,
    pub languages: Vec<String>,
    pub alphabet_hash: [u8; 32],
}

fn field<'a>(header: &'a Metadata, key: &str) -> Result<&'a str, &'static str> {
    header
        .metadata()
        .as_ref()
        .ok_or("missing model metadata")?
        .get(key)
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or("missing model field")
}

impl<'a> Weights<'a> {
    pub fn read(weights: &'a [u8], alphabet: &[u8]) -> Result<Self, &'static str> {
        let length: [u8; 8] = weights
            .first_chunk()
            .copied()
            .ok_or("missing header length")?;
        if u64::from_le_bytes(length) > MAX_HEADER as u64 || alphabet.len() > MAX_HEADER {
            return Err("model header or alphabet too large");
        }
        let (n, header) = SafeTensors::read_metadata(weights).map_err(|_| "invalid safetensors")?;
        let data = &weights[8 + n..];
        if data.len() > MAX_DATA {
            return Err("model too large");
        }

        let field = |key| field(&header, key);
        let classes = field("classes")?
            .parse::<usize>()
            .map_err(|_| "invalid class count")?;
        if !(2..=4096).contains(&classes) {
            return Err("unsupported class count");
        }
        field("training_commit")?;
        let model = Model {
            id: field("id")?.into(),
            version: field("version")?.into(),
        };
        let languages: Vec<_> = field("languages")?.split(',').map(String::from).collect();
        if languages
            .iter()
            .any(|tag| oxilangtag::LanguageTag::parse(tag.as_str()).is_err())
        {
            return Err("invalid model language");
        }
        let alphabet_hash = Sha256::digest(alphabet);
        if field("alphabet_sha256")? != format!("{alphabet_hash:x}") {
            return Err("alphabet checksum mismatch");
        }
        let alphabet = Alphabet::from_bytes(alphabet)?;

        if alphabet.classes().len() != classes {
            return Err("incorrect alphabet size");
        }
        if data
            .chunks_exact(4)
            .any(|b| !f32::from_le_bytes([b[0], b[1], b[2], b[3]]).is_finite())
        {
            return Err("non-finite model parameter");
        }

        Ok(Self {
            header,
            data,
            alphabet,
            alphabet_hash: alphabet_hash.into(),
            model,
            languages,
        })
    }

    pub fn field(&self, key: &str) -> Result<&str, &'static str> {
        field(&self.header, key)
    }

    pub fn count(&self) -> usize {
        self.header.tensors().len()
    }

    pub fn tensor(&self, name: &str, shape: &[usize]) -> Result<Tensor<'a>, &'static str> {
        let t = self.header.info(name).ok_or("missing model tensor")?;
        if t.dtype != Dtype::F32 || t.shape != shape {
            return Err("invalid model tensor type or shape");
        }
        let (start, end) = t.data_offsets;
        Ok(Tensor {
            data: &self.data[start..end],
            rows: shape[0],
            cols: shape.get(1).copied().unwrap_or(1),
        })
    }
}
