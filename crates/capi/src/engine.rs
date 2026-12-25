//! Model loading and the three requests, independent of the C boundary.
use crate::ink::Input;
use inkcommons_recognizer::decode::{BeamOptions, LanguageModel, Lexicon, OutputType, SymbolLm};
use inkcommons_recognizer::marks::MarkOrder;
use inkcommons_recognizer::math_parse::Rescoring;
use inkcommons_recognizer::math_prior::LatexPrior;
use inkcommons_recognizer::page::{
    analyze_page, recognize_math_region_rescored, recognize_math_system, PageOptions, Ruling,
};
use inkcommons_recognizer::symbol_mlp::{StrokeModel, SymbolMlp};
use inkcommons_recognizer::{CtcRecognizer, Model, Options, Tta};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Version of every request and of the load reply.
pub const REQUEST_VERSION: u32 = 1;

/// Most maths candidates per request, as in the WebAssembly maths module.
pub const MAX_MATH_CANDIDATES: usize = 16;

/// Largest accepted LaTeX prior weight, as in the WebAssembly maths module.
const MAX_PRIOR_WEIGHT: f32 = 16.;

#[derive(Debug)]
pub enum Failure {
    /// The JSON does not match the request schema.
    Request(String),
    Version(u64),
    /// Model files, ink or recognition.
    Failed(String),
}

impl Failure {
    pub fn message(&self) -> String {
        match self {
            Self::Request(m) | Self::Failed(m) => m.clone(),
            Self::Version(v) => {
                format!("unsupported request version {v}, expected {REQUEST_VERSION}")
            }
        }
    }
}

fn failed(e: impl ToString) -> Failure {
    Failure::Failed(e.to_string())
}

/// Parse a request after checking its `version` field, so that a newer host
/// gets a version error rather than a schema error.
pub fn parse<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Failure> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| Failure::Request(e.to_string()))?;
    match value.get("version").map(serde_json::Value::as_u64) {
        None => return Err(Failure::Request("missing request version".into())),
        Some(Some(v)) if v == u64::from(REQUEST_VERSION) => {}
        Some(Some(v)) => return Err(Failure::Version(v)),
        Some(None) => return Err(Failure::Request("invalid request version".into())),
    }
    serde_json::from_value(value).map_err(|e| Failure::Request(e.to_string()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TextFiles {
    weights: PathBuf,
    /// Defaults to the weights path with the extension `alphabet.txt`.
    alphabet: Option<PathBuf>,
    lexicon: Option<PathBuf>,
    /// Character LM per BCP 47 language tag.
    #[serde(default)]
    lm: BTreeMap<String, PathBuf>,
    /// Maths character LM for `inline-math` and `alphanumeric`.
    math_lm: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MathFiles {
    pairs: PathBuf,
    pairs_alphabet: PathBuf,
    context: PathBuf,
    context_alphabet: PathBuf,
    /// Model identity written into every maths result.
    id: String,
    model_version: String,
    prior: Option<PathBuf>,
    prior_weight: Option<f32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadRequest {
    #[allow(dead_code)]
    version: u32,
    text: Option<TextFiles>,
    math: Option<MathFiles>,
}

struct Text {
    model: CtcRecognizer,
    lexicon: Option<Lexicon>,
    lms: BTreeMap<String, LanguageModel>,
    math_lm: Option<LanguageModel>,
}

struct Math {
    model: StrokeModel,
    id: Model,
    prior: Option<(LatexPrior, f32)>,
}

/// Immutable after loading.
pub struct Engine {
    text: Option<Text>,
    math: Option<Math>,
}

fn read(path: &Path) -> Result<Vec<u8>, Failure> {
    std::fs::read(path).map_err(|e| Failure::Failed(format!("{}: {e}", path.display())))
}

fn read_text(path: &Path) -> Result<String, Failure> {
    String::from_utf8(read(path)?)
        .map_err(|_| Failure::Failed(format!("{}: invalid UTF-8", path.display())))
}

impl Text {
    fn load(files: TextFiles) -> Result<Self, Failure> {
        let alphabet = files
            .alphabet
            .unwrap_or_else(|| files.weights.with_extension("alphabet.txt"));
        let model =
            CtcRecognizer::from_bytes(&read(&files.weights)?, &read(&alphabet)?).map_err(failed)?;
        let lexicon = match files.lexicon {
            Some(path) => Some(Lexicon::new(read_text(&path)?.lines()).map_err(failed)?),
            None => None,
        };
        let lm = |path: &Path| LanguageModel::from_bytes(&read(path)?).map_err(failed);
        let mut lms = BTreeMap::new();
        for (language, path) in &files.lm {
            if language.trim().is_empty() {
                return Err(Failure::Request("empty LM language tag".into()));
            }
            lms.insert(language.to_ascii_lowercase(), lm(path)?);
        }
        let math_lm = files.math_lm.as_deref().map(lm).transpose()?;
        Ok(Self {
            model,
            lexicon,
            lms,
            math_lm,
        })
    }
}

impl Math {
    fn load(files: MathFiles) -> Result<Self, Failure> {
        if files.id.is_empty() || files.model_version.is_empty() {
            return Err(Failure::Request("expected a model id and version".into()));
        }
        let mlp = |weights: &Path, alphabet: &Path| {
            SymbolMlp::from_bytes(&read(weights)?, &read(alphabet)?).map_err(failed)
        };
        let model = StrokeModel::new(
            mlp(&files.pairs, &files.pairs_alphabet)?,
            mlp(&files.context, &files.context_alphabet)?,
        )
        .map_err(failed)?;
        let prior = match (files.prior, files.prior_weight) {
            (None, None) => None,
            (Some(path), Some(weight)) => {
                if !(weight.is_finite() && weight > 0. && weight <= MAX_PRIOR_WEIGHT) {
                    return Err(Failure::Request(format!(
                        "priorWeight must be above 0 and at most {MAX_PRIOR_WEIGHT}"
                    )));
                }
                Some((
                    LatexPrior::from_text(&read_text(&path)?).map_err(failed)?,
                    weight,
                ))
            }
            _ => return Err(Failure::Request("prior and priorWeight go together".into())),
        };
        Ok(Self {
            model,
            id: Model {
                id: files.id,
                version: files.model_version,
            },
            prior,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextRequest {
    #[allow(dead_code)]
    version: u32,
    ink: Input,
    /// BCP 47 decoding language. Selects the LM of that language, if loaded.
    language: Option<String>,
    max_candidates: Option<usize>,
    mark_order: Option<MarkOrder>,
    output_type: Option<OutputType>,
    #[serde(default)]
    greedy: bool,
    beam_width: Option<usize>,
    lm_order: Option<usize>,
    lm_weight: Option<f32>,
    word_bonus: Option<f32>,
    char_bonus: Option<f32>,
    /// Test-time augmentation (ADR 0053): `{"variants": 1 | 3 | 5}`, off
    /// when absent.
    tta: Option<Tta>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MathRequest {
    #[allow(dead_code)]
    version: u32,
    ink: Input,
    max_candidates: Option<usize>,
    /// Rescore with the loaded LaTeX prior (default true when one is loaded).
    prior: Option<bool>,
    /// Read a braced system of equations as a maths system result when one
    /// is found (ADR 0050, proposed). Default false: always one formula.
    systems: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageRequest {
    #[allow(dead_code)]
    version: u32,
    ink: Input,
    ruling: Option<Ruling>,
}

/// Defaults of the maths LM for the output types that use it (ADR 0032),
/// the same as the WebAssembly wrapper.
fn math_defaults(output_type: OutputType) -> Option<BeamOptions<'static>> {
    matches!(
        output_type,
        OutputType::InlineMath | OutputType::Alphanumeric
    )
    .then(|| BeamOptions {
        lm_order: 5,
        lm_weight: 0.35,
        word_bonus: 0.0,
        char_bonus: 0.5,
        ..Default::default()
    })
}

impl Text {
    fn lm(&self, languages: &[String]) -> Option<&LanguageModel> {
        languages
            .iter()
            .find_map(|tag| self.lms.get(&tag.to_ascii_lowercase()))
    }

    /// The decoder settings of the WebAssembly wrapper, with the LM chosen
    /// by language.
    fn beam(&self, r: &TextRequest, languages: &[String]) -> Result<BeamOptions<'_>, Failure> {
        let invalid = |m: &str| Failure::Request(m.into());
        let lm_options = r.lm_order.is_some() || r.lm_weight.is_some();
        let output_type = r.output_type.unwrap_or_default();
        let words = output_type.uses_words();
        let lexicon = self.lexicon.as_ref().filter(|_| words);
        let lm = self.lm(languages).filter(|_| words);
        let math = self
            .math_lm
            .as_ref()
            .and_then(|lm| Some((lm, math_defaults(output_type)?)));
        if r.greedy {
            if lexicon.is_some() || lm.is_some() || math.is_some() {
                return Err(invalid(
                    "greedy decoding requires a model without language resources",
                ));
            }
            if lm_options
                || r.beam_width.is_some()
                || r.word_bonus.is_some()
                || r.char_bonus.is_some()
            {
                return Err(invalid(
                    "greedy decoding cannot be combined with beam options",
                ));
            }
            return Ok(BeamOptions {
                width: 1,
                output_type,
                ..Default::default()
            });
        }
        let defaults = if lm.is_some() {
            BeamOptions {
                width: 4,
                lm_order: 4,
                lm_weight: 0.35,
                word_bonus: 1.5,
                char_bonus: 1.0,
                ..Default::default()
            }
        } else if let Some((_, defaults)) = math {
            defaults
        } else {
            if lm_options {
                return Err(invalid(
                    "lmOrder and lmWeight require a loaded LM for the language and output type",
                ));
            }
            BeamOptions::default()
        };
        let mut beam = BeamOptions {
            lexicon,
            lm,
            width: r.beam_width.unwrap_or(defaults.width),
            lm_order: r.lm_order.unwrap_or(defaults.lm_order),
            lm_weight: r.lm_weight.unwrap_or(defaults.lm_weight),
            word_bonus: r.word_bonus.unwrap_or(defaults.word_bonus),
            char_bonus: r.char_bonus.unwrap_or(defaults.char_bonus),
            output_type,
            ..defaults
        };
        if !(2..=256).contains(&beam.width) {
            return Err(invalid("beamWidth must be between 2 and 256"));
        }
        if (lm.is_some() || math.is_some()) && !(1..=6).contains(&beam.lm_order) {
            return Err(invalid("lmOrder must be between 1 and 6"));
        }
        if let Some((lm, _)) = math {
            beam.symbol_lm = Some(SymbolLm {
                lm,
                order: beam.lm_order,
                weight: beam.lm_weight,
                word_bonus: beam.word_bonus,
                char_bonus: beam.char_bonus,
                numeric_class: false,
            });
        }
        beam.validate().map_err(invalid)?;
        Ok(beam)
    }
}

impl Engine {
    pub fn load(request: LoadRequest) -> Result<Self, Failure> {
        if request.text.is_none() && request.math.is_none() {
            return Err(Failure::Request("expected text or math model files".into()));
        }
        Ok(Self {
            text: request.text.map(Text::load).transpose()?,
            math: request.math.map(Math::load).transpose()?,
        })
    }

    /// The text recogniser, if a text model is loaded.
    pub(crate) fn text_model(&self) -> Option<&CtcRecognizer> {
        self.text.as_ref().map(|t| &t.model)
    }

    /// `{"version", "text", "math"}`: which readers are loaded.
    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({
            "version": REQUEST_VERSION,
            "text": self.text.as_ref().map(|t| serde_json::json!({
                "languages": t.lms.keys().collect::<Vec<_>>(),
                "lexicon": t.lexicon.is_some(),
                "mathLm": t.math_lm.is_some(),
            })),
            "math": self.math.as_ref().map(|m| serde_json::json!({
                "id": m.id.id,
                "version": m.id.version,
                "prior": m.prior.is_some(),
            })),
        })
    }

    pub fn recognize_text(&self, r: TextRequest) -> Result<Vec<u8>, Failure> {
        let text = self
            .text
            .as_ref()
            .ok_or_else(|| Failure::Request("no text model loaded".into()))?;
        let mut options = Options::default();
        if let Some(language) = &r.language {
            options.languages = vec![language.clone()];
        }
        if let Some(limit) = r.max_candidates {
            options.max_candidates = limit;
        }
        if let Some(mode) = r.mark_order {
            options.mark_order = mode;
        }
        let beam = text.beam(&r, &options.languages)?;
        options.output_type = beam.output_type;
        let ink = r.ink.ink().map_err(Failure::Failed)?;
        let result = text
            .model
            .recognize_tta(&ink, &options, beam, r.tta.unwrap_or_default())
            .map_err(failed)?;
        serde_json::to_vec(&result).map_err(failed)
    }

    pub fn recognize_math(&self, r: MathRequest) -> Result<Vec<u8>, Failure> {
        let math = self
            .math
            .as_ref()
            .ok_or_else(|| Failure::Request("no maths model loaded".into()))?;
        let n = r.max_candidates.unwrap_or(5);
        if !(1..=MAX_MATH_CANDIDATES).contains(&n) {
            return Err(Failure::Request(format!(
                "maxCandidates must be between 1 and {MAX_MATH_CANDIDATES}"
            )));
        }
        let rescoring =
            math.prior
                .as_ref()
                .filter(|_| r.prior.unwrap_or(true))
                .map(|(prior, weight)| Rescoring {
                    prior,
                    weight: *weight,
                });
        let ink = r.ink.ink().map_err(Failure::Failed)?;
        if r.systems.unwrap_or(false) {
            if let Some(system) =
                recognize_math_system(&math.model, &ink, &math.id, rescoring.as_ref())
            {
                return serde_json::to_vec(&system).map_err(failed);
            }
        }
        let strokes: Vec<u32> = (0..ink.strokes.len() as u32).collect();
        let result = recognize_math_region_rescored(
            &math.model,
            &ink,
            &strokes,
            &math.id,
            n,
            rescoring.as_ref(),
        )
        .map_err(failed)?;
        serde_json::to_vec(&result).map_err(failed)
    }
}

pub fn analyze(r: PageRequest) -> Result<Vec<u8>, Failure> {
    let options = PageOptions {
        ruling: r.ruling,
        ..Default::default()
    };
    let ink = r.ink.ink().map_err(Failure::Failed)?;
    let layout = analyze_page(&ink, options).map_err(failed)?;
    serde_json::to_vec(&layout).map_err(failed)
}
