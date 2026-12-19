//! `symbol-mlp-v1` classifiers of the maths recogniser and the stroke model
//! built on them.
//!
//! A `symbol-mlp-v1` file is the safetensors export of
//! `ml/scripts/symbols.jl`: dense layers `0`, `1`, ... with `N.weight`
//! stored `[output, input]` row-major and `N.bias`, ReLU between layers and
//! none after the last. Metadata gives `architecture`, `layers`, `inputs`,
//! `classes`, `activation = "relu"`, `features` and `features_version`, and
//! for the stroke model `kind = "pairs"` or `"context"`. The adjacent
//! alphabet file lists one class label per line.
//!
//! [`StrokeModel`] scores the candidate pairs of a region and symbols in
//! context with the [`crate::stroke_graph`] features.

use crate::stroke_graph::{
    candidates, context_features, pair_features, pair_labels, region_scale, CONTEXT_FEATURES,
    PAIR_FEATURES, STROKE_GRAPH_VERSION,
};
use crate::symbol::SymbolFeatureError;
use crate::Ink;
use inkcommons_math::Symbol;
use safetensors::tensor::Metadata;
use safetensors::{Dtype, SafeTensors};

pub const SYMBOL_MLP_ARCHITECTURE: &str = "symbol-mlp-v1";
const MAX_HEADER: usize = 1 << 16;
const MAX_DATA: usize = 16 << 20;
const MAX_WIDTH: usize = 4096;
const MAX_LAYERS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StrokeModelError {
    /// The model file, its metadata or its labels are invalid.
    Model(&'static str),
    /// The input has the wrong length.
    Input { expected: usize, found: usize },
    /// The strokes cannot be described.
    Features(SymbolFeatureError),
}

impl core::fmt::Display for StrokeModelError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Model(m) => write!(f, "invalid model: {m}"),
            Self::Input { expected, found } => {
                write!(f, "expected {expected} input values, found {found}")
            }
            Self::Features(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for StrokeModelError {}

impl From<SymbolFeatureError> for StrokeModelError {
    fn from(e: SymbolFeatureError) -> Self {
        Self::Features(e)
    }
}

fn invalid(m: &'static str) -> StrokeModelError {
    StrokeModelError::Model(m)
}

struct Dense {
    /// Row-major `[outputs, inputs]`.
    weight: Vec<f32>,
    bias: Vec<f32>,
}

/// A `symbol-mlp-v1` classifier.
pub struct SymbolMlp {
    layers: Vec<Dense>,
    inputs: usize,
    labels: Vec<String>,
    features: String,
    features_version: String,
    kind: Option<String>,
}

fn field<'a>(header: &'a Metadata, key: &str) -> Option<&'a str> {
    header
        .metadata()
        .as_ref()?
        .get(key)
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
}

fn number(header: &Metadata, key: &str) -> Result<usize, StrokeModelError> {
    field(header, key)
        .ok_or(invalid("missing metadata field"))?
        .parse()
        .map_err(|_| invalid("invalid number in metadata"))
}

fn read_f32(data: &[u8]) -> Vec<f32> {
    data.chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

impl SymbolMlp {
    /// Read the safetensors bytes and the alphabet file (one label per line).
    pub fn from_bytes(weights: &[u8], alphabet: &[u8]) -> Result<Self, StrokeModelError> {
        let length: [u8; 8] = weights
            .first_chunk()
            .copied()
            .ok_or(invalid("missing header length"))?;
        if u64::from_le_bytes(length) > MAX_HEADER as u64 || alphabet.len() > MAX_HEADER {
            return Err(invalid("header or alphabet too large"));
        }
        let (n, header) =
            SafeTensors::read_metadata(weights).map_err(|_| invalid("invalid safetensors"))?;
        let data = &weights[8 + n..];
        if data.len() > MAX_DATA {
            return Err(invalid("model too large"));
        }
        if field(&header, "architecture") != Some(SYMBOL_MLP_ARCHITECTURE)
            || field(&header, "activation") != Some("relu")
        {
            return Err(invalid("expected a symbol-mlp-v1 model with ReLU"));
        }
        let count = number(&header, "layers")?;
        let inputs = number(&header, "inputs")?;
        let classes = number(&header, "classes")?;
        if !(1..=MAX_LAYERS).contains(&count)
            || !(1..=MAX_WIDTH).contains(&inputs)
            || !(2..=MAX_WIDTH).contains(&classes)
            || header.tensors().len() != 2 * count
        {
            return Err(invalid("unsupported layer count or size"));
        }
        let mut layers = Vec::with_capacity(count);
        let mut width = inputs;
        for i in 0..count {
            let w = header
                .info(&format!("{i}.weight"))
                .ok_or(invalid("missing weight"))?;
            let b = header
                .info(&format!("{i}.bias"))
                .ok_or(invalid("missing bias"))?;
            if w.dtype != Dtype::F32 || b.dtype != Dtype::F32 || w.shape.len() != 2 {
                return Err(invalid("expected F32 matrices and vectors"));
            }
            let outputs = w.shape[0];
            if w.shape[1] != width || b.shape != [outputs] || !(1..=MAX_WIDTH).contains(&outputs) {
                return Err(invalid("layer shapes do not chain"));
            }
            let slice = |(start, end): (usize, usize)| {
                data.get(start..end)
                    .ok_or(invalid("tensor outside the data"))
            };
            let layer = Dense {
                weight: read_f32(slice(w.data_offsets)?),
                bias: read_f32(slice(b.data_offsets)?),
            };
            if layer.weight.len() != outputs * width || layer.bias.len() != outputs {
                return Err(invalid("tensor size does not match its shape"));
            }
            if layer
                .weight
                .iter()
                .chain(&layer.bias)
                .any(|v| !v.is_finite())
            {
                return Err(invalid("non-finite parameter"));
            }
            layers.push(layer);
            width = outputs;
        }
        if width != classes {
            return Err(invalid("last layer does not match the class count"));
        }
        let text = core::str::from_utf8(alphabet).map_err(|_| invalid("alphabet is not UTF-8"))?;
        let labels: Vec<String> = text
            .strip_suffix('\n')
            .ok_or(invalid("alphabet must end with a newline"))?
            .split('\n')
            .map(String::from)
            .collect();
        if labels.len() != classes || labels.iter().any(String::is_empty) {
            return Err(invalid("alphabet does not match the class count"));
        }
        let features = field(&header, "features").ok_or(invalid("missing features"))?;
        let features_version =
            field(&header, "features_version").ok_or(invalid("missing features version"))?;
        Ok(Self {
            layers,
            inputs,
            labels,
            features: features.into(),
            features_version: features_version.into(),
            kind: field(&header, "kind").map(String::from),
        })
    }

    pub fn inputs(&self) -> usize {
        self.inputs
    }

    /// Class labels in output order.
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// Feature family and version the model was trained on.
    pub fn features(&self) -> (&str, &str) {
        (&self.features, &self.features_version)
    }

    pub fn kind(&self) -> Option<&str> {
        self.kind.as_deref()
    }

    /// Raw scores, one per class.
    pub fn logits(&self, input: &[f32]) -> Result<Vec<f32>, StrokeModelError> {
        if input.len() != self.inputs {
            return Err(StrokeModelError::Input {
                expected: self.inputs,
                found: input.len(),
            });
        }
        let mut x = input.to_vec();
        for (i, layer) in self.layers.iter().enumerate() {
            let width = x.len();
            let mut y = layer.bias.clone();
            for (o, out) in y.iter_mut().enumerate() {
                let row = &layer.weight[o * width..(o + 1) * width];
                *out += row.iter().zip(&x).map(|(w, v)| w * v).sum::<f32>();
            }
            if i + 1 < self.layers.len() {
                y.iter_mut().for_each(|v| *v = v.max(0.));
            }
            x = y;
        }
        Ok(x)
    }

    /// Softmax of [`Self::logits`].
    pub fn probabilities(&self, input: &[f32]) -> Result<Vec<f32>, StrokeModelError> {
        let mut p = self.logits(input)?;
        let max = p.iter().copied().fold(f32::MIN, f32::max);
        p.iter_mut().for_each(|v| *v = (*v - max).exp());
        let total: f32 = p.iter().sum();
        p.iter_mut().for_each(|v| *v /= total);
        Ok(p)
    }
}

/// Class probabilities of one candidate pair `(a, b)` of region strokes,
/// `a` written first, in the order of [`pair_labels`].
#[derive(Clone, Debug, PartialEq)]
pub struct PairScores {
    pub a: u32,
    pub b: u32,
    pub probabilities: Vec<f32>,
}

/// The pair classifier and the symbol-in-context classifier of M8.8.
pub struct StrokeModel {
    /// One or more members; with several, every probability is the
    /// arithmetic mean of the members' probabilities (seed ensemble).
    pairs: Vec<SymbolMlp>,
    context: Vec<SymbolMlp>,
}

fn mean_probabilities(models: &[SymbolMlp], input: &[f32]) -> Result<Vec<f32>, StrokeModelError> {
    let mut sum = models[0].probabilities(input)?;
    for m in &models[1..] {
        for (s, p) in sum.iter_mut().zip(m.probabilities(input)?) {
            *s += p;
        }
    }
    let n = models.len() as f32;
    sum.iter_mut().for_each(|s| *s /= n);
    Ok(sum)
}

impl StrokeModel {
    /// Check that both models read version 1 stroke graph features with the
    /// expected labels.
    pub fn new(pairs: SymbolMlp, context: SymbolMlp) -> Result<Self, StrokeModelError> {
        let version = STROKE_GRAPH_VERSION.to_string();
        for (model, kind, inputs) in [
            (&pairs, "pairs", PAIR_FEATURES),
            (&context, "context", CONTEXT_FEATURES),
        ] {
            if model.features() != ("inkcommons-stroke-graph", version.as_str())
                || model.kind() != Some(kind)
                || model.inputs() != inputs
            {
                return Err(invalid("expected stroke graph v1 pairs and context models"));
            }
        }
        if pairs.labels() != pair_labels() {
            return Err(invalid("unexpected pair labels"));
        }
        if !context
            .labels()
            .iter()
            .map(String::as_str)
            .eq(Symbol::all().map(Symbol::latex))
        {
            return Err(invalid("context labels differ from the vocabulary"));
        }
        Ok(Self {
            pairs: vec![pairs],
            context: vec![context],
        })
    }

    /// A seed ensemble: every member is checked as by [`StrokeModel::new`]
    /// and the scores are the mean of the members' probabilities.
    pub fn ensemble(members: Vec<(SymbolMlp, SymbolMlp)>) -> Result<Self, StrokeModelError> {
        let mut out = Self {
            pairs: Vec::new(),
            context: Vec::new(),
        };
        for (p, c) in members {
            let one = Self::new(p, c)?;
            out.pairs.extend(one.pairs);
            out.context.extend(one.context);
        }
        if out.pairs.is_empty() {
            return Err(invalid("an ensemble needs at least one member"));
        }
        Ok(out)
    }

    /// Class probabilities of the region strokes `(a, b)`, `a < b`, as for
    /// a candidate pair, with the region scale `scale`.
    pub fn score_pair(
        &self,
        ink: &Ink,
        strokes: &[u32],
        a: u32,
        b: u32,
        scale: f32,
    ) -> Result<Vec<f32>, StrokeModelError> {
        mean_probabilities(&self.pairs, &pair_features(ink, strokes, a, b, scale)?)
    }

    /// Region scale and the scores of every candidate pair of the region.
    pub fn score_pairs(
        &self,
        ink: &Ink,
        strokes: &[u32],
    ) -> Result<(f32, Vec<PairScores>), StrokeModelError> {
        let scale = region_scale(ink, strokes)?;
        let mut out = Vec::new();
        for (a, b) in candidates(ink, strokes)? {
            let features = pair_features(ink, strokes, a, b, scale)?;
            out.push(PairScores {
                a,
                b,
                probabilities: mean_probabilities(&self.pairs, &features)?,
            });
        }
        // Exploration (2026-12-19): INKREC_TIMING=W adds W times a binned
        // log likelihood ratio of the pen-up gap to the merge log odds of
        // consecutive strokes. Fitted on 325 aligned pairs of one writer.
        if let Some(w) = std::env::var("INKREC_TIMING")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
        {
            const EDGES: [f32; 7] = [120., 180., 250., 350., 500., 750., 1200.];
            const LLR: [f32; 8] = [2.89, 3.01, 1.34, 1.16, -0.51, -1.87, -2.95, -2.86];
            for pair in &mut out {
                if pair.b != pair.a + 1 {
                    continue;
                }
                let last = ink.strokes[strokes[pair.a as usize] as usize].points.last();
                let first = ink.strokes[strokes[pair.b as usize] as usize]
                    .points
                    .first();
                let (Some(t0), Some(t1)) = (last.and_then(|p| p.t), first.and_then(|p| p.t)) else {
                    continue;
                };
                let gap = t1 - t0;
                let k = EDGES.iter().position(|&e| gap < e).unwrap_or(7);
                let p = pair.probabilities[1].clamp(1e-6, 1. - 1e-6);
                let odds = (p / (1. - p)).ln() + w * LLR[k];
                let q = 1. / (1. + (-odds).exp());
                let rest = (1. - q) / (1. - p);
                for (i, v) in pair.probabilities.iter_mut().enumerate() {
                    *v = if i == 1 { q } else { *v * rest };
                }
            }
        }
        Ok((scale, out))
    }

    /// Class probabilities, in vocabulary order, of the symbol made of the
    /// region strokes `symbol`.
    pub fn score_symbol(
        &self,
        ink: &Ink,
        strokes: &[u32],
        symbol: &[u32],
        scale: f32,
    ) -> Result<Vec<f32>, StrokeModelError> {
        mean_probabilities(
            &self.context,
            &context_features(ink, strokes, symbol, scale)?,
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A `symbol-mlp-v1` file with the given layers, as `ml/scripts/symbols.jl`
    /// writes it. Each layer is `(outputs, inputs, weight row-major, bias)`.
    pub(crate) fn export(layers: &[(usize, usize, Vec<f32>, Vec<f32>)], extra: &str) -> Vec<u8> {
        export_with(layers, "symbol-mlp-v1", "test", extra)
    }

    pub(crate) fn export_with(
        layers: &[(usize, usize, Vec<f32>, Vec<f32>)],
        architecture: &str,
        features: &str,
        extra: &str,
    ) -> Vec<u8> {
        let mut entries = Vec::new();
        let mut data = Vec::new();
        for (i, (o, n, w, b)) in layers.iter().enumerate() {
            for (name, values, shape) in [
                ("weight", w, format!("[{o},{n}]")),
                ("bias", b, format!("[{o}]")),
            ] {
                let start = data.len();
                values
                    .iter()
                    .for_each(|v: &f32| data.extend(v.to_le_bytes()));
                entries.push(format!(
                    r#""{i}.{name}":{{"dtype":"F32","shape":{shape},"data_offsets":[{start},{}]}}"#,
                    data.len()
                ));
            }
        }
        let (first, last) = (&layers[0], layers.last().unwrap());
        let header = format!(
            r#"{{"__metadata__":{{"architecture":"{architecture}","activation":"relu","layers":"{}","inputs":"{}","classes":"{}","features":"{features}","features_version":"1"{extra}}},{}}}"#,
            layers.len(),
            first.1,
            last.0,
            entries.join(",")
        );
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend(header.as_bytes());
        bytes.extend(data);
        bytes
    }

    #[test]
    fn forward_pass_applies_relu_between_layers_only() {
        // 2 inputs -> 2 hidden -> 2 classes.
        let bytes = export(
            &[
                (2, 2, vec![1., 0., 0., -1.], vec![0., 0.]),
                (2, 2, vec![1., 1., -1., 0.], vec![0.5, 0.]),
            ],
            "",
        );
        let mlp = SymbolMlp::from_bytes(&bytes, b"a\nb\n").unwrap();
        assert_eq!(mlp.labels(), ["a", "b"]);
        assert_eq!(mlp.features(), ("test", "1"));
        // Hidden: relu([3, -2]) = [3, 0]. Output: [3.5, -3].
        assert_eq!(mlp.logits(&[3., 2.]).unwrap(), [3.5, -3.]);
        let p = mlp.probabilities(&[3., 2.]).unwrap();
        assert!((p[0] + p[1] - 1.).abs() < 1e-6 && p[0] > 0.99);
        assert_eq!(
            mlp.logits(&[1.]),
            Err(StrokeModelError::Input {
                expected: 2,
                found: 1
            })
        );
    }

    #[test]
    fn invalid_models_are_rejected() {
        let layer = (2, 2, vec![1., 0., 0., 1.], vec![0., 0.]);
        let good = export(std::slice::from_ref(&layer), "");
        assert!(SymbolMlp::from_bytes(&good, b"a\nb\n").is_ok());
        assert!(SymbolMlp::from_bytes(&good, b"a\n").is_err());
        assert!(SymbolMlp::from_bytes(&good, b"a\nb").is_err());
        let nan = export(&[(2, 2, vec![f32::NAN, 0., 0., 1.], vec![0., 0.])], "");
        assert!(SymbolMlp::from_bytes(&nan, b"a\nb\n").is_err());
        let broken = export(&[layer.clone(), (2, 3, vec![0.; 6], vec![0.; 2])], "");
        assert!(SymbolMlp::from_bytes(&broken, b"a\nb\n").is_err());
        let other = export_with(std::slice::from_ref(&layer), "symbol-mlp-v9", "test", "");
        assert!(SymbolMlp::from_bytes(&other, b"a\nb\n").is_err());
        assert!(SymbolMlp::from_bytes(&good[..20], b"a\nb\n").is_err());
    }

    #[test]
    fn the_stroke_model_checks_its_two_parts() {
        let labels = pair_labels();
        let classes = Symbol::all().count();
        let zero = |outputs: usize, inputs: usize| {
            [(
                outputs,
                inputs,
                vec![0.; outputs * inputs],
                vec![0.; outputs],
            )]
        };
        let graph = "inkcommons-stroke-graph";
        let pair_text: String = labels.iter().map(|l| format!("{l}\n")).collect();
        let symbol_text: String = Symbol::all().map(|s| format!("{}\n", s.latex())).collect();
        let pairs = |features| {
            let bytes = export_with(
                &zero(labels.len(), PAIR_FEATURES),
                SYMBOL_MLP_ARCHITECTURE,
                features,
                r#","kind":"pairs""#,
            );
            SymbolMlp::from_bytes(&bytes, pair_text.as_bytes()).unwrap()
        };
        let context = |features| {
            let bytes = export_with(
                &zero(classes, CONTEXT_FEATURES),
                SYMBOL_MLP_ARCHITECTURE,
                features,
                r#","kind":"context""#,
            );
            SymbolMlp::from_bytes(&bytes, symbol_text.as_bytes()).unwrap()
        };
        // A wrong feature family is refused, and so are swapped parts.
        assert!(StrokeModel::new(pairs("test"), context("test")).is_err());
        assert!(StrokeModel::new(context(graph), pairs(graph)).is_err());
        let model = StrokeModel::new(pairs(graph), context(graph)).unwrap();
        // Zero weights: uniform scores for every candidate pair.
        let ink = Ink {
            strokes: vec![
                crate::Stroke {
                    points: vec![crate::Point::new(0., 0.), crate::Point::new(1., 1.)],
                },
                crate::Stroke {
                    points: vec![crate::Point::new(2., 0.), crate::Point::new(3., 1.)],
                },
            ],
        };
        let (scale, scores) = model.score_pairs(&ink, &[0, 1]).unwrap();
        assert_eq!(scale, 1.);
        assert_eq!(scores.len(), 1);
        assert_eq!((scores[0].a, scores[0].b), (0, 1));
        let uniform = 1. / labels.len() as f32;
        assert!(scores[0]
            .probabilities
            .iter()
            .all(|p| (p - uniform).abs() < 1e-6));
        let symbol = model.score_symbol(&ink, &[0, 1], &[1], scale).unwrap();
        assert_eq!(symbol.len(), classes);

        // A seed ensemble averages the members' probabilities: a member
        // sure of the first label and a uniform one give half of each.
        let sure = {
            let mut bias = vec![0.; labels.len()];
            bias[0] = 100.;
            let bytes = export_with(
                &[(
                    labels.len(),
                    PAIR_FEATURES,
                    vec![0.; labels.len() * PAIR_FEATURES],
                    bias,
                )],
                SYMBOL_MLP_ARCHITECTURE,
                graph,
                r#","kind":"pairs""#,
            );
            SymbolMlp::from_bytes(&bytes, pair_text.as_bytes()).unwrap()
        };
        assert!(StrokeModel::ensemble(Vec::new()).is_err());
        assert!(StrokeModel::ensemble(vec![(context(graph), pairs(graph))]).is_err());
        let both =
            StrokeModel::ensemble(vec![(pairs(graph), context(graph)), (sure, context(graph))])
                .unwrap();
        let (_, mixed) = both.score_pairs(&ink, &[0, 1]).unwrap();
        let p = &mixed[0].probabilities;
        assert!((p[0] - (1. + uniform) / 2.).abs() < 1e-5);
        assert!(p[1..].iter().all(|q| (q - uniform / 2.).abs() < 1e-5));
    }
}
