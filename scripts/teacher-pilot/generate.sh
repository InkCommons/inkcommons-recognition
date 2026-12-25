#!/bin/sh
# Teacher pilot inputs: synthetic lines and pages rendered to images.
# usage: generate.sh BIN_DIR POPULATION.json OUT_DIR  (all synthetic; run from the repository root)
set -eu
bin=$1; pop=$2; out=$3
mkdir -p "$out"
# The M2.12 population config without its [coherence] section: that section
# rejects writers by the M2.9 read-back, which would bias the comparison of
# M2.9 with a teacher. The pilot wants unfiltered writers.
sed '/^\[coherence\]/,/^\[/{/^\[coherence\]/d;/^\[/!d}' data/synth/m212/population.toml > "$out/population.toml"
julia --project="${JULIA_PROJECT:-ml}" ml/scripts/teacher_pilot.jl layout "$out/layout.json"
# Engine hands (default writer prior), single lines.
"$bin/inksynth" images --seed 9101 --limit 200 --lines 1 --capture clean --ruling plain --out "$out/lines-engine"
# PluColl training-writer population styles (publishable, >= 5 writers per group).
"$bin/inksynth" images --seed 9102 --limit 200 --lines 1 --capture clean --ruling plain --config "$out/population.toml" --population "$pop" --out "$out/lines-population"
# Pages: 8 lines, population styles, layout drawn from the synthetic layout population, two rulings.
"$bin/inksynth" images --seed 9103 --limit 20 --lines 8 --capture clean --ruling seyes --config "$out/population.toml" --population "$pop" --page-layout "$out/layout.json" --out "$out/pages-seyes"
"$bin/inksynth" images --seed 9104 --limit 20 --lines 8 --capture clean --ruling lined --config "$out/population.toml" --population "$pop" --page-layout "$out/layout.json" --out "$out/pages-lined"
# Stress lines: the random writer prior pushed to the engine's bounds
# (variation, jitter, shape jitter, tight letters; the sed also sets the
# [writer] jitter), to check that the teacher flags degraded ink. Not a
# realistic population: a probe of the filter only. Written beside OUT_DIR
# (OUT_DIR-stress) so that it is scored on its own.
mkdir -p "$out-stress"
sed -e 's/^source = "population"/source = "random"/' \
    -e 's/^variation = .*/variation = [1.6, 2.0]/' \
    -e 's/^jitter = .*/jitter = [3.0, 4.0]/' \
    -e 's/^shape_jitter = .*/shape_jitter = [2.5, 4.0]/' \
    -e 's/^letter_spacing = .*/letter_spacing = [-0.3, 0.0]/' \
    "$out/population.toml" > "$out-stress/stress.toml"
"$bin/inksynth" images --seed 9105 --limit 100 --lines 1 --capture clean --ruling plain --config "$out-stress/stress.toml" --population "$pop" --out "$out-stress/lines-stress"
