use super::encoder::{Direction, Encoder};
use super::{CtcRecognizer, FeatureConfig};
use crate::weights::Weights;
use sha2::{Digest, Sha256};

pub(super) fn load(weights: &[u8], alphabet: &[u8]) -> Result<CtcRecognizer, &'static str> {
    let source = Weights::read(weights, alphabet)?;
    let field = |key| source.field(key);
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
    let classes = source.alphabet.classes().len();
    if field("architecture")? != "bilstm-ctc-v1"
        || number("inputs")? != 3
        || !(1..=16).contains(&layers)
        || !(1..=1024).contains(&h)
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

    if source.count() != 6 * layers + 2 {
        return Err("incorrect tensor count");
    }
    let tensor = |name: &str, shape: &[usize]| source.tensor(name, shape);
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
        alphabet_hash: source.alphabet_hash,
        encoder,
        alphabet: source.alphabet,
        config,
        model: source.model,
        languages: source.languages,
    })
}
