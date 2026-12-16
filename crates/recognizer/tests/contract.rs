use inkcommons_recognizer::{
    Candidate, Error, Ink, Model, Options, Recognition, Recognizer, RESULT_VERSION,
};

/// A stand-in recogniser that shows how backends plug in.
struct Constant(Vec<String>);

impl Recognizer for Constant {
    fn languages(&self) -> &[String] {
        &self.0
    }

    fn recognize(&self, ink: &Ink, options: &Options) -> Result<Recognition, Error> {
        if ink.point_count() == 0 {
            return Err(Error::EmptyInk);
        }
        let language = options
            .languages
            .iter()
            .find(|l| self.0.contains(l))
            .ok_or(Error::UnsupportedLanguage)?;
        Ok(Recognition {
            version: RESULT_VERSION,
            partial: false,
            candidates: vec![Candidate {
                text: "bonjour".into(),
                score: 1.0,
                spans: vec![],
            }],
            language: language.clone(),
            model: Model {
                id: "constant".into(),
                version: "1".into(),
            },
        })
    }
}

#[test]
fn empty_ink_is_an_error() {
    let r = Constant(vec!["fr".into()]);
    assert_eq!(
        r.recognize(&Ink::default(), &Options::default()),
        Err(Error::EmptyInk)
    );
}

#[test]
fn language_negotiation_uses_the_first_supported_tag() {
    let r = Constant(vec!["en".into()]);
    let mut ink = Ink::default();
    ink.strokes.push(inkcommons_recognizer::Stroke {
        points: vec![inkcommons_recognizer::Point::new(0.0, 0.0)],
    });
    let result = r.recognize(&ink, &Options::default()).unwrap();
    result.validate_for(&ink).unwrap();
    assert_eq!(result.language, "en");
    assert_eq!(result.best().unwrap().text, "bonjour");
}
