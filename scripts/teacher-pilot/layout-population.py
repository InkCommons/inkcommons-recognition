#!/usr/bin/env python3
"""Write a hand-made synthetic page-layout population for the teacher pilot.

Not measured on any writer: every value is a documented guess in x-heights,
wide enough to vary pages (spacing, margin drift, baseline bow, word offsets,
size drift). Format as in crates/synth/tests/images.rs.
usage: layout-population.py OUT.json
"""
import json
import sys


def summary(between_mean, between_sd, within_sd=0.0, n_of="line_pairs"):
    return {"kind": "continuous", "unit": "x_height", "n": 40, "n_of": n_of,
            "status": "ok", "within": {"mean": between_mean, "sd": within_sd},
            "between": {"mean": between_mean, "sd": between_sd}}


profile = {
    "format": "inkcommons-style-profile", "version": 1, "scope": "population",
    "layout": {
        "line": {
            "spacing": summary(3.4, 0.5, 0.25),
            "margin_drift": summary(0.1, 0.35),
            "left_margin": summary(0.0, 0.0, 0.4, "lines"),
            "baseline_bow": summary(0.0, 0.15, n_of="lines"),
            "word_offset_sd": summary(0.08, 0.04, n_of="lines"),
        },
        "size_drift": {
            "along_line": summary(0.0, 0.008, n_of="lines"),
            "down_page": summary(0.0, 0.05, n_of="pages"),
        },
    },
    "privacy": {"classification": "aggregate", "publishable": True},
    "note": "teacher pilot: hand-made synthetic layout, no writer measured",
}
with open(sys.argv[1], "w") as f:
    json.dump(profile, f, indent=1)
