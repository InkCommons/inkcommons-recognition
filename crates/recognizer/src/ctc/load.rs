use super::encoder::{Direction, Encoder};
use super::{Alphabet, CtcRecognizer, FeatureConfig, Model};
use safetensors::{Dtype, SafeTensors};
use sha2::{Digest, Sha256};

const MAX_HEADER: usize = 1 << 16;
const MAX_DATA: usize = 64 << 20;

// A validated row-major matrix, or a column vector for a bias.
struct Tensor<'a> {
    data: &'a [u8],
    rows: usize,
    cols: usize,
}

impl Tensor<'_> {
    fn pack(&self) -> Vec<f32> {
        let mut packed = vec![0.; self.rows * self.cols];
        for (i, bytes) in self.data.chunks_exact(4).enumerate() {
            let at = (i % self.cols) * self.rows + i / self.cols;
            packed[at] = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        }
        packed
    }
}

pub(super) fn load(weights: &[u8], alphabet: &[u8]) -> Result<CtcRecognizer, &'static str> {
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
    let info = header.metadata().as_ref().ok_or("missing model metadata")?;
    let field = |key: &str| {
        info.get(key)
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or("missing model field")
    };
    let number = |key| {
        field(key)?
            .parse::<usize>()
            .map_err(|_| "invalid model size")
    };
    let float = |key| {
        field(key)?
            .parse::<f32>()
            .map_err(|_| "invalid feature parameter")
    };
    let layers = number("layers")?;
    let h = number("hidden")?;
    let classes = number("classes")?;
    if field("architecture")? != "bilstm-ctc-v1"
        || number("inputs")? != 3
        || !(1..=16).contains(&layers)
        || !(1..=1024).contains(&h)
        || !(2..=4096).contains(&classes)
    {
        return Err("unsupported architecture or dimensions");
    }
    let config = FeatureConfig {
        version: field("features_version")?
            .parse()
            .map_err(|_| "invalid feature version")?,
        step: float("step")?,
        baseline: float("baseline")?,
        slant: float("slant")?,
    };
    config
        .validate()
        .map_err(|_| "unsupported feature configuration")?;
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
    if alphabet.classes().len() != classes || header.tensors().len() != 6 * layers + 2 {
        return Err("incorrect alphabet or tensor count");
    }

    // Validate the entire layout before allocating packed weights. Safetensors
    // has already checked offsets, payload length and shape products.
    let tensor = |name: &str, shape: &[usize]| {
        let t = header.info(name).ok_or("missing model tensor")?;
        if t.dtype != Dtype::F32 || t.shape != shape {
            return Err("invalid model tensor type or shape");
        }
        let (start, end) = t.data_offsets;
        Ok(Tensor {
            data: &data[start..end],
            rows: shape[0],
            cols: shape.get(1).copied().unwrap_or(1),
        })
    };
    let mut stack = Vec::new();
    for i in 0..layers {
        let width = if i == 0 { 3 } else { 2 * h };
        let direction = |dir: &str| -> Result<_, &'static str> {
            Ok([
                tensor(&format!("{i}.{dir}.Wi"), &[4 * h, width])?,
                tensor(&format!("{i}.{dir}.Wh"), &[4 * h, h])?,
                tensor(&format!("{i}.{dir}.bias"), &[4 * h])?,
            ])
        };
        stack.push([direction("forward")?, direction("backward")?]);
    }
    let weight = tensor("head.weight", &[classes, 2 * h])?;
    let bias = tensor("head.bias", &[classes])?;
    if data
        .chunks_exact(4)
        .any(|b| !f32::from_le_bytes([b[0], b[1], b[2], b[3]]).is_finite())
    {
        return Err("non-finite model parameter");
    }
    let encoder = Encoder {
        layers: stack
            .into_iter()
            .map(|layer| {
                layer.map(|[wi, wh, bias]| Direction {
                    wi: wi.pack(),
                    wh: wh.pack(),
                    bias: bias.pack(),
                })
            })
            .collect(),
        hidden: h,
        weight: weight.pack(),
        bias: bias.pack(),
    };
    Ok(CtcRecognizer {
        base_hash: Some(Sha256::digest(weights).into()),
        alphabet_hash: alphabet_hash.into(),
        encoder,
        alphabet,
        config,
        model,
        languages,
    })
}
