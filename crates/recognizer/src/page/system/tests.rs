//! Synthetic geometry and recognition results, no model: the checks of the
//! site's `recognition/build/system-rows.test.cjs` (inkcommons.github.io
//! PR #168), which this module replaces as the reference.
use super::*;
use crate::math::{MathRecognition, MathRegion, MathSymbol};
use crate::page::PageLayout;
use std::cell::Cell;
use std::f64::consts::PI;

type Paths = Vec<Vec<(f64, f64)>>;

fn ink(paths: &[Vec<(f64, f64)>]) -> Ink {
    Ink {
        strokes: paths
            .iter()
            .map(|p| Stroke {
                points: p
                    .iter()
                    .map(|&(x, y)| Point::new(x as f32, y as f32))
                    .collect(),
            })
            .collect(),
    }
}

fn pts(list: &[(f64, f64)]) -> Vec<(f64, f64)> {
    list.to_vec()
}

fn span(stroke: u32) -> InkRange {
    InkRange {
        stroke,
        start: 0,
        end: 2,
    }
}

// The site's fakes leave scores unset. 0.7 passes none of the score tests
// (`>= 0.8` for a known label, `< 0.6` for a weak one), as unset does.
fn sym(label: &str, ink: Vec<InkRange>) -> MathSymbol {
    MathSymbol {
        label: label.into(),
        score: 0.7,
        ink,
        alternatives: Vec::new(),
    }
}

fn cand(latex: &str, symbols: Vec<MathSymbol>) -> MathCandidate {
    MathCandidate {
        score: 0.5,
        symbols,
        relations: Vec::new(),
        latex: latex.into(),
        mathml: String::new(),
        unassigned: Vec::new(),
    }
}

fn rec(candidates: Vec<MathCandidate>, partial: bool) -> MathRecognition {
    MathRecognition {
        version: 1,
        vocabulary: "inkcommons-math/1".into(),
        partial,
        model: Model {
            id: "synthetic".into(),
            version: "0".into(),
        },
        candidates,
    }
}

fn page(unresolved: &[u32], regions: Vec<(Vec<u32>, MathRecognition)>) -> MathPage {
    MathPage {
        layout: PageLayout {
            unresolved: unresolved.to_vec(),
            ..PageLayout::default()
        },
        math: regions
            .into_iter()
            .map(|(strokes, result)| MathRegion {
                strokes,
                truth: None,
                result: Some(result),
            })
            .collect(),
    }
}

type ReadFn<'a> = Box<dyn Fn(&Ink, usize) -> MathRecognition + 'a>;
type PageFn<'a> = Box<dyn Fn(&Ink) -> MathPage + 'a>;

struct Fake<'a> {
    page: PageFn<'a>,
    read: ReadFn<'a>,
}

impl SystemReader for Fake<'_> {
    fn recognize(&self, ink: &Ink, n: usize) -> Result<MathRecognition, Error> {
        Ok((self.read)(ink, n))
    }
    fn recognize_page(&self, ink: &Ink, _: usize) -> Result<MathPage, Error> {
        Ok((self.page)(ink))
    }
}

fn no_page<'a>() -> PageFn<'a> {
    Box::new(|_| panic!("unexpected page reading"))
}

fn no_read<'a>() -> ReadFn<'a> {
    Box::new(|_, _| panic!("unexpected row reading"))
}

fn read(reader: &Fake, paths: &[Vec<(f64, f64)>]) -> Option<Vec<MathCandidate>> {
    read_system(reader, &ink(paths))
        .unwrap()
        .map(|s| s.rows.iter().map(|r| r.candidate().clone()).collect())
}

fn first_y(ink: &Ink) -> f32 {
    ink.strokes[0].points[0].y
}

fn equation(latex: &str) -> MathCandidate {
    cand(
        latex,
        vec![
            sym("x", vec![span(0)]),
            sym("=", vec![span(1), span(2)]),
            sym("3", vec![span(3)]),
        ],
    )
}

fn other() -> MathCandidate {
    equation("x = 3")
}

fn lower() -> MathCandidate {
    equation("y = 4")
}

fn bounds(top: f64, bottom: f64, left: f64, right: f64) -> Bounds {
    Bounds {
        left,
        right,
        top,
        bottom,
    }
}

#[test]
fn separates_three_to_six_rows() {
    let frame = bounds(0., 150., 0., 12.);
    let path = |top: f64| bounds(top, top + 25., 24., 48.);
    let all: Vec<Bounds> = [
        110., 10., 60., -1., 10., 60., 110., 10., 60., 110., 10., 60., 110.,
    ]
    .iter()
    .map(|&t| if t < 0. { frame } else { path(t) })
    .collect();
    assert_eq!(
        separate_rows(&all, 3, Bands::Boxes),
        Some(vec![
            vec![1, 4, 7, 10],
            vec![2, 5, 8, 11],
            vec![0, 6, 9, 12]
        ])
    );
    assert_eq!(
        separate_rows(&all[..all.len() - 1], 3, Bands::Boxes),
        Some(vec![])
    );
    let mut extra = all.clone();
    extra.push(path(175.));
    assert_eq!(separate_rows(&extra, 3, Bands::Boxes), Some(vec![]));
    let two: Vec<Bounds> = all.iter().copied().filter(|b| b.top != 110.).collect();
    assert_eq!(separate_rows(&two, 3, Bands::Boxes), None);
    let stack = |n: usize| {
        let mut b = vec![bounds(0., n as f64 * 50., 0., 12.)];
        b.extend((0..n * 4).map(|i| path(10. + (i / 4) as f64 * 50.)));
        b
    };
    assert_eq!(separate_rows(&stack(6), 0, Bands::Boxes).unwrap().len(), 6);
    assert_eq!(separate_rows(&stack(7), 0, Bands::Boxes), Some(vec![]));
}

#[test]
fn separates_rows_on_cores_with_descenders_and_fractions() {
    // A 300-high brace; rows at 0-60, 100-160 and a taller fraction row at
    // 200-300. Row 0 has a descender down to 115, into row 1. Row 2 has two
    // symbols at the bar's height (210-250), a numerator (200-235), a bar
    // (245-249, x 100-180) and a denominator (262-300, x 120-150).
    let frame = bounds(0., 300., 0., 12.);
    let glyph = |top: f64, x: f64| bounds(top, top + 60., x, x + 20.);
    let mut all = vec![frame];
    all.extend([24., 48., 72.].map(|x| glyph(0., x)));
    all.push(bounds(10., 115., 96., 116.)); // descender
    all.extend([24., 48., 72., 96.].map(|x| glyph(100., x)));
    all.extend([24., 48.].map(|x| bounds(210., 250., x, x + 18.)));
    all.extend([100., 130., 160.].map(|x| bounds(200., 235., x, x + 18.)));
    all.push(bounds(245., 249., 100., 180.)); // fraction bar
    all.push(bounds(262., 300., 120., 150.)); // denominator
    let rows = Some(vec![
        vec![1, 2, 3, 4],
        vec![5, 6, 7, 8],
        vec![9, 10, 11, 12, 13, 14, 15],
    ]);
    assert_eq!(separate_rows(&all, 0, Bands::Cores), rows);
    // The first rule joins rows 0 and 1 at the descender and leaves the
    // denominator alone: no system.
    assert_eq!(separate_rows(&all, 0, Bands::Boxes), Some(vec![]));
    // A band wider than the bar is a row of its own, not a denominator.
    let mut wide = all.clone();
    wide[15] = bounds(262., 316., 40., 220.);
    assert_ne!(separate_rows(&wide, 0, Bands::Cores), rows);
    // The same refusals as the first rule: a short row, a row past the brace.
    let short: Vec<Bounds> = all
        .iter()
        .copied()
        .filter(|b| b.left != 72. || b.top != 100.)
        .collect();
    assert_eq!(separate_rows(&short, 0, Bands::Cores), Some(vec![]));
    let mut extra = all.clone();
    extra.extend([24., 48., 72., 96.].map(|x| glyph(420., x)));
    assert_eq!(separate_rows(&extra, 0, Bands::Cores), Some(vec![]));
}

#[test]
fn prefers_a_baseline_reading_only_with_aligned_bars() {
    let line: Paths = vec![
        vec![(0., 0.), (0., 10.)],
        vec![(0., 4.), (0., 4.)],
        vec![(0., 6.), (0., 6.)],
        vec![(0., 1.), (0., 9.)],
    ];
    let best = equation("x = ^ { 3 }");
    let rows = [vec![0, 1, 2, 3], vec![4, 5, 6, 7], vec![8, 9, 10, 11]];
    let run = |candidates: Vec<MathCandidate>, last: &Paths, partial: bool| {
        let reader = Fake {
            page: no_page(),
            read: Box::new(move |_, _| rec(candidates.clone(), partial)),
        };
        let all: Paths = [line.clone(), line.clone(), last.clone()].concat();
        read_rows(&reader, &ink(&all), &rows)
            .unwrap()
            .map(|r| r.into_iter().map(|(_, c)| c).collect::<Vec<_>>())
    };
    let three = Some(vec![other(), other(), other()]);
    assert_eq!(run(vec![best.clone(), other()], &line, false), three);
    let nested = equation("x ^ { = 3 }");
    assert_eq!(run(vec![nested.clone(), other()], &line, false), three);
    let mut high = line.clone();
    high[0] = vec![(0., 7.), (0., 15.)];
    assert_eq!(run(vec![nested, other()], &high, false), None);
    assert_eq!(run(vec![best.clone()], &line, false), None);
    let mut short = line.clone();
    short[3] = vec![(0., 0.), (0., 2.)];
    assert_eq!(run(vec![best.clone(), other()], &short, false), None);
    let mut reversed = other();
    reversed.symbols.reverse();
    assert_eq!(run(vec![best.clone(), reversed], &line, false), None);
    let mut unassigned = other();
    unassigned.unassigned = vec![span(1)];
    assert_eq!(run(vec![unassigned], &line, false), None);
    assert_eq!(run(vec![other()], &line, true), None);
    assert_eq!(run(vec![equation("x + 3")], &line, false), None);
    assert_eq!(run(vec![], &line, false), None);

    let mut digits = other().symbols;
    digits.push(sym("2", vec![span(4)]));
    let power = cand("x = 3 ^ { 2 }", digits.clone());
    let decimal = cand("x = 3 2", digits);
    let pair = |top: f64, bottom: f64| {
        let mut paths = line.clone();
        paths.push(vec![(0., top), (0., bottom)]);
        let answers = vec![power.clone(), decimal.clone()];
        let reader = Fake {
            page: no_page(),
            read: Box::new(move |_, _| rec(answers.clone(), false)),
        };
        read_rows(&reader, &ink(&paths), &[vec![0, 1, 2, 3, 4]])
            .unwrap()
            .map(|r| r.into_iter().map(|(_, c)| c).collect::<Vec<_>>())
    };
    assert_eq!(pair(1., 9.), Some(vec![decimal.clone()]));
    assert_eq!(pair(-2., 3.), Some(vec![power.clone()]));
    assert_eq!(pair(-3., 7.), Some(vec![power.clone()]));
}

fn sharp_brace() -> Vec<(f64, f64)> {
    pts(&[
        (15., 0.),
        (7., 10.),
        (7., 56.),
        (0., 75.),
        (7., 94.),
        (7., 140.),
        (15., 150.),
    ])
}

// Three rows of four strokes, written bottom row first, on a sloped page.
fn sloped_system(slope: f64) -> Paths {
    let mut paths = vec![sharp_brace()];
    for row in [2., 0., 1.] {
        for x in [24., 48., 72., 96.] {
            paths.push(
                [4., 46.]
                    .iter()
                    .map(|&y| (x, y + row * 50. + slope * x))
                    .collect(),
            );
        }
    }
    paths
}

#[test]
fn reads_three_rows_after_projection_without_moving_ink() {
    for slope in [-0.16, 0., 0.16] {
        let paths = sloped_system(slope);
        let seen = RefCell::new(Vec::new());
        let reader = Fake {
            page: Box::new(|_| page(&[], vec![])),
            read: Box::new(|ink, _| {
                seen.borrow_mut().push(
                    ink.strokes
                        .iter()
                        .map(|s| s.points[0].y.round() as i32)
                        .collect::<Vec<_>>(),
                );
                rec(vec![other()], false)
            }),
        };
        assert_eq!(read(&reader, &paths), Some(vec![other(); 3]));
        assert_eq!(
            *seen.borrow(),
            [4, 54, 104].map(|y| vec![y; 4]).to_vec(),
            "slope {slope}"
        );
        let mut crossed = paths.clone();
        crossed.push(vec![(40., 5.), (40., 145.)]);
        assert_eq!(read(&reader, &crossed), None);
        let plus = Fake {
            page: Box::new(|_| page(&[], vec![])),
            read: Box::new(|_, _| rec(vec![equation("x + 1")], false)),
        };
        assert_eq!(read(&plus, &paths), None);
    }
}

#[test]
fn an_ambiguous_mark_sends_no_partition_to_the_reader() {
    let mut paths = vec![sharp_brace()];
    for dy in [0., 50., 100.] {
        for x in [24., 32., 40., 48.] {
            paths.push(vec![(x, 13. + dy), (x, 36. + dy)]);
        }
    }
    paths.push(vec![(200., 50.), (204., 50.)]);
    let calls = Cell::new(0);
    let reader = Fake {
        page: no_page(),
        read: Box::new(|_, _| {
            calls.set(calls.get() + 1);
            rec(vec![other()], false)
        }),
    };
    assert_eq!(read(&reader, &paths), None);
    assert_eq!(calls.get(), 0);
}

#[test]
fn page_regions_must_own_every_stroke_once() {
    let paths: Paths = sloped_system(0.)[..9].to_vec();
    let reader = |ids: Vec<u32>| Fake {
        page: Box::new(move |_| {
            page(
                &[0],
                vec![
                    (vec![1, 2, 3, 4], rec(vec![other()], false)),
                    (ids.clone(), rec(vec![other()], false)),
                ],
            )
        }),
        read: no_read(),
    };
    assert_eq!(
        read(&reader(vec![5, 6, 7, 8]), &paths),
        Some(vec![other(), other()])
    );
    assert_eq!(read(&reader(vec![4, 6, 7, 8]), &paths), None);
}

fn lines() -> Paths {
    let mut paths = Vec::new();
    for y in [10., 65.] {
        for x in [30., 45., 60., 75.] {
            paths.push(vec![(x, y), (x, y + 22.)]);
        }
    }
    paths
}

fn curly() -> Vec<(f64, f64)> {
    pts(&[
        (16., 0.),
        (4., 12.),
        (2., 22.),
        (12., 34.),
        (15., 39.),
        (3., 52.),
        (9., 68.),
        (10., 75.),
        (1., 90.),
        (0., 95.),
        (5., 100.),
    ])
}

fn uneven() -> Vec<(f64, f64)> {
    pts(&[
        (20., 0.),
        (6., 10.),
        (0., 20.),
        (8., 32.),
        (15., 39.),
        (20., 46.),
        (10., 54.),
        (16., 65.),
        (16., 74.),
        (13., 90.),
        (20., 100.),
    ])
}

fn upright() -> Vec<(f64, f64)> {
    let mut path = curly()[..8].to_vec();
    path.extend([(4., 88.), (4., 100.)]);
    path
}

fn reversed(path: &[(f64, f64)]) -> Vec<(f64, f64)> {
    path.iter().rev().copied().collect()
}

fn with(mut paths: Paths, mark: Vec<(f64, f64)>) -> Paths {
    paths.push(mark);
    paths
}

fn pair_reader<'a>(bottom: MathCandidate) -> Fake<'a> {
    Fake {
        page: Box::new(move |_| {
            page(
                &[8],
                vec![
                    (vec![0, 1, 2, 3], rec(vec![other()], false)),
                    (vec![4, 5, 6, 7], rec(vec![bottom.clone()], false)),
                ],
            )
        }),
        read: no_read(),
    }
}

#[test]
fn rounded_braces_over_two_page_regions() {
    let pair = Some(vec![other(), lower()]);
    let reader = pair_reader(lower());
    for curve in [curly(), reversed(&curly())] {
        assert_eq!(read(&reader, &with(lines(), curve)), pair);
    }
    // One curl may be much narrower, with its shoulder close to the middle.
    let flipped: Vec<_> = uneven().iter().map(|&(x, y)| (x, 100. - y)).collect();
    for path in [uneven(), flipped] {
        for curve in [path.clone(), reversed(&path)] {
            assert_eq!(read(&reader, &with(lines(), curve)), pair);
        }
    }
    // A full upper hook and a lower shoulder that bends inward and
    // finishes vertically, without turning back out at the pen lift.
    for curve in [upright(), reversed(&upright())] {
        assert_eq!(read(&reader, &with(lines(), curve)), pair);
    }
    // An endpoint can fall just short of the center of the outer equation.
    let short: Vec<_> = uneven().iter().map(|&(x, y)| (x, 22. + 0.78 * y)).collect();
    assert_eq!(read(&reader, &with(lines(), short)), pair);
    let mut unassigned = lower();
    unassigned.unassigned = vec![span(3)];
    for invalid in [unassigned, equation("y =")] {
        assert_eq!(read(&pair_reader(invalid), &with(lines(), curly())), None);
    }
}

fn by_first_row<'a>() -> ReadFn<'a> {
    Box::new(|ink, _| {
        rec(
            vec![if first_y(ink) == 10. {
                other()
            } else {
                lower()
            }],
            false,
        )
    })
}

fn interrupted<'a>() -> Fake<'a> {
    Fake {
        page: Box::new(|_| page(&[1, 8], vec![])),
        read: by_first_row(),
    }
}

fn absorbed<'a>() -> Fake<'a> {
    Fake {
        page: Box::new(|_| {
            page(
                &[1],
                [vec![2, 3], vec![4, 5, 8], vec![6, 7]]
                    .into_iter()
                    .map(|s| (s, rec(vec![other()], false)))
                    .collect(),
            )
        }),
        read: by_first_row(),
    }
}

#[test]
fn split_pages_fall_back_to_the_brace_middle() {
    let pair = Some(vec![other(), lower()]);
    // A page split can leave a minus sign unresolved and a separate text
    // fragment on the left. Descenders can slightly overlap the next line.
    assert_eq!(read(&interrupted(), &with(lines(), upright())), pair);
    // The page reader may absorb the brace as a symbol in a third
    // fragment, leaving only a detached operator unresolved.
    assert_eq!(read(&absorbed(), &with(lines(), uneven())), pair);
    let missing_brace = Fake {
        page: Box::new(|_| page(&[1], vec![])),
        read: by_first_row(),
    };
    assert_eq!(read(&missing_brace, &with(lines(), uneven())), None);
    let mut overlapping = lines();
    overlapping[3][1].1 = 66.;
    assert_eq!(
        read(&interrupted(), &with(overlapping.clone(), uneven())),
        pair
    );
    let mut crossing = lines();
    crossing[3][1].1 = 90.;
    assert_eq!(
        read(&interrupted(), &with(crossing.clone(), uneven())),
        None
    );
    assert_eq!(read(&absorbed(), &with(crossing, uneven())), None);
    let partial = Fake {
        page: Box::new(|_| page(&[1, 8], vec![])),
        read: Box::new(|_, _| rec(vec![other()], true)),
    };
    assert_eq!(read(&partial, &with(overlapping, uneven())), None);
}

fn slant(path: &[(f64, f64)], slope: f64) -> Vec<(f64, f64)> {
    path.iter().map(|&(x, y)| (x + slope * y, y)).collect()
}

fn stem() -> Vec<(f64, f64)> {
    pts(&[
        (12., 0.),
        (0., 20.),
        (14., 45.),
        (3., 52.),
        (17., 70.),
        (12., 91.),
        (12., 100.),
    ])
}

#[test]
fn one_merged_region_needs_an_equality_in_each_row() {
    let mut crowded = lines();
    crowded[0][1].1 = 63.;
    crowded[7][0].1 = 41.;
    let crowded_ink = ink(&crowded);
    let merged = |bars: Vec<u32>, ids: Vec<u32>, partial: bool| {
        let expected = crowded_ink.clone();
        Fake {
            page: Box::new(move |_| {
                let symbols = bars.iter().map(|&id| sym("=", vec![span(id)])).collect();
                MathPage {
                    layout: PageLayout::default(),
                    math: vec![MathRegion {
                        strokes: ids.clone(),
                        truth: None,
                        result: Some(rec(vec![cand("", symbols)], partial)),
                    }],
                }
            }),
            read: Box::new(move |ink, _| {
                let top = ink.strokes[0] == expected.strokes[0];
                let want = if top {
                    &expected.strokes[..4]
                } else {
                    &expected.strokes[4..]
                };
                assert_eq!(ink.strokes, want);
                rec(vec![if top { other() } else { lower() }], false)
            }),
        }
    };
    let all: Vec<u32> = (0..9).collect();
    let pair = Some(vec![other(), lower()]);
    let leaning = slant(&stem(), 0.12);
    for curve in [leaning.clone(), reversed(&leaning), slant(&stem(), -0.12)] {
        assert_eq!(
            read(
                &merged(vec![1, 5], all.clone(), false),
                &with(crowded.clone(), curve)
            ),
            pair
        );
    }
    for bars in [vec![1], vec![1, 2], vec![1, 5, 6], vec![1, 8]] {
        assert_eq!(
            read(
                &merged(bars, all.clone(), false),
                &with(crowded.clone(), leaning.clone())
            ),
            None
        );
    }
    let reordered = vec![8, 0, 4, 1, 5, 2, 6, 3, 7];
    let at = |ids: Vec<u32>, partial| {
        read(
            &merged(vec![3, 4], ids, partial),
            &with(crowded.clone(), leaning.clone()),
        )
    };
    assert_eq!(at(reordered.clone(), false), pair);
    assert_eq!(at(reordered.clone(), true), None);
    assert_eq!(at(reordered[..8].to_vec(), false), None);
    assert_eq!(at([&reordered[..8], &[0]].concat(), false), None);
    let mut colliding = crowded.clone();
    let x = colliding[0][0].0;
    colliding[7].iter_mut().for_each(|p| p.0 = x);
    assert_eq!(
        read(
            &merged(vec![1, 5], all.clone(), false),
            &with(colliding, leaning)
        ),
        None
    );
    let round: Vec<_> = stem()
        .iter()
        .map(|&(_, y)| (12. * (1. - (PI * y / 100.).sin()), y))
        .collect();
    assert_eq!(
        read(
            &merged(vec![1, 5], all, false),
            &with(crowded, slant(&round, 0.12))
        ),
        None
    );
}

// One symbol per stroke, or, split, the first symbol on strokes 0 and 1.
fn labelled(labels: &[&str], ink: &Ink, split: bool) -> MathCandidate {
    let symbols = labels
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let strokes = if split && i == 0 {
                vec![0, 1]
            } else {
                vec![i + usize::from(split)]
            };
            MathSymbol {
                label: (*label).into(),
                score: 0.9,
                ink: strokes
                    .into_iter()
                    .map(|s| InkRange {
                        stroke: s as u32,
                        start: 0,
                        end: ink.strokes[s].points.len() as u32,
                    })
                    .collect(),
                alternatives: Vec::new(),
            }
        })
        .collect();
    MathCandidate {
        mathml: labels.concat(),
        ..cand(&labels.join(" "), symbols)
    }
}

fn arcs() -> Paths {
    vec![
        pts(&[(26., 10.), (34., 20.), (26., 32.)]),
        pts(&[(40., 10.), (32., 20.), (40., 32.)]),
    ]
}

#[test]
fn a_detached_arc_is_reclaimed_only_by_a_joint_reading() {
    let detached: Paths = [arcs(), lines()[1..].to_vec(), vec![curly()]].concat();
    let detached_ink = ink(&detached);
    let restored = labelled(&["x", "y", "=", "5"], &detached_ink, true);
    let rereads = Cell::new(0);
    let reader = |answer: MathCandidate, skip: u32| {
        let expected = detached_ink.strokes[..5].to_vec();
        let rereads = &rereads;
        Fake {
            page: Box::new(move |_| {
                page(
                    &[9],
                    vec![
                        (vec![1 - skip, 2, 3, 4], rec(vec![other()], false)),
                        (vec![5, 6, 7, 8], rec(vec![lower()], false)),
                    ],
                )
            }),
            read: Box::new(move |ink, _| {
                rereads.set(rereads.get() + 1);
                assert_eq!(ink.strokes, expected);
                rec(vec![answer.clone()], false)
            }),
        }
    };
    for skip in [0, 1] {
        assert_eq!(
            read(&reader(restored.clone(), skip), &detached),
            Some(vec![restored.clone(), lower()])
        );
    }
    assert_eq!(rereads.get(), 2);
    let separate = labelled(&["a", "b", "y", "=", "5"], &detached_ink, false);
    assert_eq!(read(&reader(separate, 0), &detached), None);
    let mut unassigned = restored.clone();
    unassigned.unassigned = vec![span(0)];
    assert_eq!(read(&reader(unassigned, 0), &detached), None);
    let mut distant = detached.clone();
    distant[0].iter_mut().for_each(|p| p.0 += 100.);
    assert_eq!(read(&reader(restored.clone(), 0), &distant), None);
    let mut across = detached.clone();
    across[0].push((34., 80.));
    assert_eq!(read(&reader(restored.clone(), 0), &across), None);
    assert_eq!(rereads.get(), 4);
    let duplicate = with(detached.clone(), arcs()[0].clone());
    assert_eq!(read(&reader(restored.clone(), 0), &duplicate), None);

    // A lower-row omission also uses row-local indices, with the brace first.
    let second: Paths = arcs()
        .iter()
        .map(|p| p.iter().map(|&(x, y)| (x, y + 55.)).collect())
        .collect();
    let below: Paths = [second, lines()[5..].to_vec()].concat();
    let below_ink = ink(&below);
    let bottom = Fake {
        page: Box::new(|_| {
            page(
                &[0],
                vec![
                    (vec![1, 2, 3, 4], rec(vec![other()], false)),
                    (vec![6, 7, 8, 9], rec(vec![lower()], false)),
                ],
            )
        }),
        read: Box::new(|ink, _| {
            assert_eq!(ink.strokes, below_ink.strokes);
            rec(vec![restored.clone()], false)
        }),
    };
    let paths: Paths = [vec![curly()], lines()[..4].to_vec(), below].concat();
    let system = read_system(&bottom, &ink(&paths)).unwrap().unwrap();
    assert_eq!(system.brace, 0);
    assert_eq!(system.rows[1].strokes, [5, 6, 7, 8, 9]);
    assert_eq!(system.rows[1].candidate(), &restored);
}

fn joined() -> Vec<(f64, f64)> {
    [
        (0., 5.),
        (5., 1.),
        (9., 4.),
        (10., 10.),
        (6., 16.),
        (0., 20.),
        (4., 16.),
        (13., 7.),
        (18., 0.),
        (14., 6.),
        (13., 12.),
        (17., 16.),
        (20., 15.),
    ]
    .iter()
    .map(|&(x, y)| (x + 30., y + 65.))
    .collect()
}

fn retry_reader<'a>(isolated: &'a str, incomplete: bool, upper: &'a [&'a str]) -> Fake<'a> {
    Fake {
        page: Box::new(|_| page(&[1, 8], vec![])),
        read: Box::new(move |ink, _| {
            if ink.strokes.len() == 1 {
                return rec(vec![labelled(&[isolated], ink, false)], false);
            }
            if first_y(ink) == 10. {
                return rec(vec![labelled(upper, ink, false)], false);
            }
            if ink.strokes.len() == 4 {
                let mut weak = labelled(&["v", "1", "=", "3"], ink, false);
                weak.symbols[0].score = 0.5;
                weak.symbols[1].score = 0.5;
                return rec(vec![weak], false);
            }
            let first = labelled(&["x", "1", "=", "3"], ink, true);
            let mut next = labelled(&["x", "y", "=", "3"], ink, true);
            if incomplete {
                next.symbols[1].ink[0].end -= 1;
            }
            rec(vec![first, next], false)
        }),
    }
}

#[test]
fn a_joined_x_is_split_once_with_support_from_the_other_row() {
    const UPPER: &[&str] = &["x", "y", "=", "5"];
    let paths: Paths = [
        lines()[..4].to_vec(),
        vec![joined()],
        lines()[5..].to_vec(),
        vec![uneven()],
    ]
    .concat();
    let second = |reader: &Fake, paths: &Paths| read(reader, paths).unwrap()[1].clone();
    let result = second(&retry_reader("y", false, UPPER), &paths);
    assert_eq!(result.latex, "x y = 3");
    assert_eq!(result.mathml, "xy=3");
    assert_eq!(
        result.symbols[0].ink,
        [InkRange {
            stroke: 0,
            start: 0,
            end: joined().len() as u32
        }]
    );
    assert_eq!(
        second(&retry_reader("g", false, UPPER), &paths).latex,
        "x 1 = 3"
    );
    assert_eq!(
        second(&retry_reader("y", true, UPPER), &paths).latex,
        "x 1 = 3"
    );
    let no_support = retry_reader("y", false, &["a", "b", "=", "5"]);
    assert_eq!(second(&no_support, &paths).latex, "v 1 = 3");
    let mut plain_v = paths.clone();
    plain_v[4] = pts(&[(30., 65.), (40., 85.), (50., 65.)]);
    assert_eq!(
        second(&retry_reader("y", false, UPPER), &plain_v).latex,
        "v 1 = 3"
    );
}

#[test]
fn ordinary_marks_are_no_brace() {
    let reader = pair_reader(lower());
    // The curl must span both equations, not sit above or below them.
    let shifted: Vec<_> = curly().iter().map(|&(x, y)| (x, y + 80.)).collect();
    assert_eq!(read(&reader, &with(lines(), shifted)), None);
    let at = |path: Vec<(f64, f64)>, y: f64, x: f64| -> Vec<(f64, f64)> {
        path.into_iter()
            .map(|(px, py)| (if py == y { x } else { px }, py))
            .collect()
    };
    let mut no_turn = curly()[..8].to_vec();
    no_turn.push((10., 100.));
    let mut cut_short = curly()[..8].to_vec();
    cut_short.push((4., 100.));
    let mut jitter = curly()[..8].to_vec();
    jitter.extend([(4., 98.), (4., 100.)]);
    let mut no_hook = upright();
    no_hook[0] = (2., 0.);
    let ordinary = vec![
        no_turn,
        cut_short,
        jitter,
        no_hook,
        at(upright(), 52., 11.), // no central cusp
        at(uneven(), 90., 16.),  // no lower hook
        at(uneven(), 54., 16.),  // no indentation
        at(uneven(), 90., 15.9), // negligible turn
        uneven()
            .into_iter()
            .map(|(x, y)| (x, if y == 65. { 42. } else { y }))
            .collect(), // backtracking
        curly()
            .iter()
            .map(|&(_, y)| (16. * (1. - (PI * y / 100.).sin()), y))
            .collect(),
        curly().iter().map(|&(_, y)| (16. * y / 100., y)).collect(),
        curly().iter().map(|&(x, y)| (16. - x, y)).collect(),
        at(curly(), 52., 12.),
    ];
    for (i, mark) in ordinary.into_iter().enumerate() {
        assert_eq!(read(&reader, &with(lines(), mark)), None, "mark {i}");
    }
}

const S_OUTLINE: [(f64, f64); 19] = [
    (0.8, 0.),
    (0.45, 0.03),
    (0.2, 0.08),
    (0.15, 0.14),
    (0.25, 0.2),
    (0.45, 0.27),
    (0.5, 0.33),
    (0.4, 0.39),
    (0.2, 0.44),
    (0.02, 0.48),
    (0., 0.49),
    (0.15, 0.5),
    (0.5, 0.53),
    (0.85, 0.58),
    (0.95, 0.64),
    (0.9, 0.72),
    (0.88, 0.82),
    (0.92, 0.92),
    (1., 1.),
];

fn outline_at(outline: &[(f64, f64)], top: f64, height: f64) -> Vec<(f64, f64)> {
    outline
        .iter()
        .map(|&(x, y)| (x * height / 10., top + y * height))
        .collect()
}

fn fragmented<'a>() -> Fake<'a> {
    absorbed()
}

#[test]
fn an_s_shaped_brace_reads_the_same_in_every_pen_order() {
    let s_brace = outline_at(&S_OUTLINE, 20., 100.);
    let mut tall = lines();
    tall[7] = pts(&[(75., 58.), (75., 87.)]);
    for at in [0, 4, 8] {
        let mut paths = tall.clone();
        paths.insert(at, s_brace.clone());
        let system = read_system(&fragmented(), &ink(&paths)).unwrap().unwrap();
        assert_eq!(system.brace, at as u32);
        let rows: Vec<_> = system.rows.iter().map(|r| r.candidate().clone()).collect();
        assert_eq!(rows, [other(), lower()]);
    }
    // Without the curl, or with the lower arm cut short, it is no brace.
    let flat: Vec<_> = S_OUTLINE
        .iter()
        .map(|&(x, y)| (if y < 0.4 && x < 0.45 { 0.45 } else { x }, y))
        .collect();
    let stub: Vec<_> = S_OUTLINE
        .iter()
        .map(|&(x, y)| (if y == 1. { 0.3 } else { x }, y))
        .collect();
    let arc: Vec<_> = S_OUTLINE
        .iter()
        .map(|&(_, y)| (1. - (PI * y).sin(), y))
        .collect();
    for outline in [flat, stub, arc] {
        assert_eq!(
            read(
                &fragmented(),
                &with(tall.clone(), outline_at(&outline, 20., 100.))
            ),
            None
        );
    }
    // Two regions from the page stay its own answer, even when they
    // disagree with the geometry. An incomplete equation is never read.
    let two_regions = Fake {
        page: Box::new(|_| {
            page(
                &[8],
                vec![
                    (vec![0, 1, 2, 3, 4], rec(vec![other()], false)),
                    (vec![5, 6, 7], rec(vec![other()], false)),
                ],
            )
        }),
        read: by_first_row(),
    };
    assert_eq!(
        read(&two_regions, &with(tall.clone(), s_brace.clone())),
        Some(vec![other(), other()])
    );
    // Two regions that split a row at an operator, leaving the minus sign
    // unresolved, do not stand against the geometry.
    let split_row = Fake {
        page: Box::new(|_| {
            page(
                &[1, 8],
                vec![
                    (vec![0, 2, 3], rec(vec![equation("x 3")], false)),
                    (vec![4, 5, 6, 7], rec(vec![lower()], false)),
                ],
            )
        }),
        read: by_first_row(),
    };
    assert_eq!(
        read(&split_row, &with(tall.clone(), s_brace.clone())),
        Some(vec![other(), lower()])
    );
    let incomplete = Fake {
        page: fragmented().page,
        read: Box::new(|_, _| rec(vec![equation("x +")], false)),
    };
    assert_eq!(read(&incomplete, &with(tall.clone(), s_brace)), None);
    // A stroke on the brace's middle, with no empty band around it, or a
    // row far from the middle half, keeps the pair unread.
    let mut centered = tall.clone();
    centered[7] = pts(&[(75., 60.), (75., 80.)]);
    assert_eq!(
        read(
            &fragmented(),
            &with(centered, outline_at(&S_OUTLINE, 25., 90.))
        ),
        None
    );
    assert_eq!(
        read(
            &fragmented(),
            &with(tall, outline_at(&S_OUTLINE, -60., 160.))
        ),
        None
    );
}

#[test]
fn projections_of_a_system() {
    let row = |latex: &str, mathml: &str| SystemRow {
        strokes: vec![1, 2],
        result: rec(
            vec![MathCandidate {
                mathml: format!(
                    "<math xmlns=\"http://www.w3.org/1998/Math/MathML\">{mathml}</math>"
                ),
                ..cand(latex, Vec::new())
            }],
            false,
        ),
    };
    let system = MathSystem {
        brace: 0,
        rows: vec![row("x = 1", "<mi>x</mi>"), row("y = 2", "<mi>y</mi>")],
    };
    assert_eq!(
        system.latex(),
        "\\begin{cases} x = 1 \\\\ y = 2 \\end{cases}"
    );
    assert_eq!(
        system.mathml(),
        "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mrow><mo stretchy=\"true\">{</mo>\
         <mtable><mtr data-row=\"0\"><mtd><mrow><mi>x</mi></mrow></mtd></mtr>\
         <mtr data-row=\"1\"><mtd><mrow><mi>y</mi></mrow></mtd></mtr></mtable></mrow></math>"
    );
}

fn classic() -> Vec<(f64, f64)> {
    pts(&[
        (10., 0.),
        (5., 10.),
        (5., 40.),
        (0., 50.),
        (5., 60.),
        (5., 90.),
        (10., 100.),
    ])
}

fn detected(mark: Vec<(f64, f64)>) -> bool {
    let shifted = |dx: f64| -> Paths {
        lines()
            .into_iter()
            .map(|p| p.into_iter().map(|(x, y)| (x + dx, y)).collect())
            .collect()
    };
    let width = mark.iter().map(|p| p.0).fold(0., f64::max);
    possible_brace(&ink(&with(shifted(width), mark))).is_some()
}

#[test]
fn the_site_browser_marks_are_braces_and_straight_angles_are_not() {
    // The marks of the site's recognition/build/formula.cjs.
    let mut short = classic()[..6].to_vec();
    short.push((5., 100.));
    let scaled = |n: f64| {
        classic()
            .iter()
            .map(|&(x, y)| (x * n / 2., y * n / 2.))
            .collect()
    };
    for mark in [
        classic(),
        short.clone(),
        reversed(&short),
        curly(),
        uneven(),
        scaled(3.),
        scaled(6.),
    ] {
        assert!(detected(mark.clone()), "{mark:?}");
    }
    let angle: Vec<(f64, f64)> = (0..=10)
        .map(|i| {
            let y = 10. * i as f64;
            (10. * (y - 50.).abs() / 50., y)
        })
        .collect();
    assert!(!detected(angle.clone()));
    assert!(!detected(reversed(&angle)));
}
