use super::{analyze_page, apply_overrides, Override, PageLayout, PageOptions};
use crate::{Error, Ink, Options, Recognition, Recognizer};
use std::collections::{BTreeMap, BTreeSet};

/// One final reading per layout line. Every span indexes the original page.
/// These independent snapshots are for display, not a document annotation.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct PageRecognition {
    pub layout: PageLayout,
    pub results: Vec<Recognition>,
}

/// Analyse a page and recognise each complete text line in capture order.
pub fn recognize_page(
    model: &dyn Recognizer,
    ink: &Ink,
    options: &Options,
    page: PageOptions,
) -> Result<PageRecognition, Error> {
    recognize_layout(model, ink, options, analyze_page(ink, page)?)
}

/// Recognise each text line of a given layout of `ink`, for instance one
/// with host overrides applied, as one batch request per line.
pub fn recognize_layout(
    model: &dyn Recognizer,
    ink: &Ink,
    options: &Options,
    layout: PageLayout,
) -> Result<PageRecognition, Error> {
    let mut results = Vec::new();
    for line in &layout.lines {
        let local = select(ink, &line.strokes);
        let result = model.recognize(&local, options)?;
        results.push(project(result, &local, &line.strokes, ink)?);
    }
    Ok(PageRecognition { layout, results })
}

fn select(ink: &Ink, map: &[u32]) -> Ink {
    Ink {
        strokes: map
            .iter()
            .map(|&i| ink.strokes[i as usize].clone())
            .collect(),
    }
}

pub(crate) fn project(
    result: Recognition,
    local: &Ink,
    map: &[u32],
    page: &Ink,
) -> Result<Recognition, Error> {
    if result.partial {
        return Err(Error::Backend("expected a final line reading".into()));
    }
    remap(result, local, map, page)
}

fn remap(
    mut result: Recognition,
    local: &Ink,
    map: &[u32],
    page: &Ink,
) -> Result<Recognition, Error> {
    let invalid = |s: &str| Error::Backend(s.into());
    result.validate_for(local).map_err(invalid)?;
    for candidate in &mut result.candidates {
        for span in &mut candidate.spans {
            for range in &mut span.ink {
                range.stroke = map[range.stroke as usize];
            }
        }
    }
    result.validate_for(page).map_err(invalid)?;
    Ok(result)
}

/// Handle of an active override, unique within one [`PageRecognizer`].
pub type OverrideId = u64;

/// Recompute the layout on each edit, then apply the host overrides.
/// Reuse final line-local results only for identical ordered host IDs and
/// samples under the same model/options, so only lines whose membership or
/// ink changed are read again.
pub struct PageRecognizer<'a> {
    model: &'a dyn Recognizer,
    options: Options,
    revision: Option<u64>,
    cache: BTreeMap<Vec<u64>, (Ink, Recognition)>,
    overrides: Vec<(OverrideId, Override)>,
    next: OverrideId,
}

impl<'a> PageRecognizer<'a> {
    pub fn new(model: &'a dyn Recognizer, options: &Options) -> Self {
        Self {
            model,
            options: options.clone(),
            revision: None,
            cache: BTreeMap::new(),
            overrides: Vec::new(),
            next: 0,
        }
    }

    /// Add an override after the active ones. It takes effect at the next
    /// `update`, which the host calls with a new revision.
    pub fn apply(&mut self, o: Override) -> OverrideId {
        let id = self.next;
        self.next += 1;
        self.overrides.push((id, o));
        id
    }

    /// Remove an active override, for instance to undo it. The next
    /// `update` gives the partition without it.
    pub fn remove(&mut self, id: OverrideId) -> Option<Override> {
        let at = self.overrides.iter().position(|(i, _)| *i == id)?;
        Some(self.overrides.remove(at).1)
    }

    /// Active overrides in application order.
    pub fn overrides(&self) -> impl Iterator<Item = (OverrideId, &Override)> {
        self.overrides.iter().map(|(id, o)| (*id, o))
    }

    /// Like `update`, without reading anything as final or touching the
    /// cache: lines with a cached final reading keep it, every other line
    /// gets the model's partial [`Recognizer::preview`]. The revision must
    /// be newer than the last `update`; the final `update` of the same
    /// revision may follow.
    pub fn preview(
        &self,
        revision: u64,
        ink: &Ink,
        ids: &[u64],
        page: PageOptions,
    ) -> Result<PageRecognition, Error> {
        let layout = self.layout(revision, ink, ids, page)?;
        let mut results = Vec::new();
        for line in &layout.lines {
            let (key, local) = key(ink, ids, &line.strokes);
            let result = match self.cache.get(&key) {
                Some((previous, result)) if *previous == local => {
                    project(result.clone(), &local, &line.strokes, ink)?
                }
                _ => {
                    let mut result = self.model.preview(&local, &self.options)?;
                    result.partial = true;
                    remap(result, &local, &line.strokes, ink)?
                }
            };
            results.push(result);
        }
        Ok(PageRecognition { layout, results })
    }

    fn layout(
        &self,
        revision: u64,
        ink: &Ink,
        ids: &[u64],
        page: PageOptions,
    ) -> Result<PageLayout, Error> {
        if self.revision.is_some_and(|prev| prev >= revision) {
            return Err(Error::Backend("stale page revision".into()));
        }
        if ids.len() != ink.strokes.len() || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
        {
            return Err(Error::Backend("expected unique page stroke IDs".into()));
        }
        let mut layout = analyze_page(ink, page)?;
        let active: Vec<_> = self.overrides.iter().map(|(_, o)| o.clone()).collect();
        apply_overrides(&mut layout, ink, ids, &active);
        Ok(layout)
    }

    /// Supply one unique stable host ID per stroke, including empties.
    /// Undo is a new revision. Failed calls leave the last good cache intact.
    /// The host must also discard replies superseded while in transit.
    pub fn update(
        &mut self,
        revision: u64,
        ink: &Ink,
        ids: &[u64],
        page: PageOptions,
    ) -> Result<PageRecognition, Error> {
        let layout = self.layout(revision, ink, ids, page)?;
        let mut results = Vec::new();
        let mut cache = BTreeMap::new();
        for line in &layout.lines {
            let (key, local) = key(ink, ids, &line.strokes);
            let result = match self.cache.get(&key) {
                Some((previous, result)) if *previous == local => result.clone(),
                _ => self.model.recognize(&local, &self.options)?,
            };
            results.push(project(result.clone(), &local, &line.strokes, ink)?);
            cache.insert(key, (local, result));
        }
        self.revision = Some(revision);
        self.cache = cache;
        Ok(PageRecognition { layout, results })
    }
}

fn key(ink: &Ink, ids: &[u64], strokes: &[u32]) -> (Vec<u64>, Ink) {
    let key = strokes.iter().map(|&i| ids[i as usize]).collect();
    (key, select(ink, strokes))
}
