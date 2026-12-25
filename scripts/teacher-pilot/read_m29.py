#!/usr/bin/env python3
"""Read back every rendered line's source InkML with the M2.9 preview.

Top-1 of `inkrec recognize` (no language model), one call per line. Pages
are read line by line with the true segmentation, so this is an upper bound
on what M2.9 does on a page.
usage: read_m29.py INKREC MODEL.safetensors DATA_DIR OUT.jsonl
"""
import json
import pathlib
import subprocess
import sys

inkrec, model, data, out = sys.argv[1:5]
data = pathlib.Path(data)
with open(out, "w") as w:
    for index in sorted(data.glob("*/*/*/index.jsonl")):
        corpus = index.parents[2]
        language = index.parent.name
        for row in map(json.loads, open(index)):
            reads = []
            for line in row["lines"]:
                r = subprocess.run([inkrec, "recognize", model, str(corpus / line["inkml"]), language],
                                   capture_output=True, text=True, check=True)
                best = [l for l in r.stdout.splitlines() if not l.startswith("order")][0]
                reads.append(best.split("\t", 1)[1])
            w.write(json.dumps({"set": corpus.name, "path": row["path"], "text": "\n".join(reads)},
                               ensure_ascii=False) + "\n")
