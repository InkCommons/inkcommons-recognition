#!/usr/bin/env python3
"""Score teacher and M2.9 readings of the pilot against the synthetic truth.

CER and WER are edit distances over the pooled truth length of a group
(characters, or words split on spaces and line breaks). "Folded" also
lowercases, drops punctuation and accents, and squeezes spaces: it shows
how much of an error is only case, punctuation or accents. "Capped" limits
each image's character errors to its truth length, so that one runaway
reading (a repetition loop) cannot dominate a group. Agreement is the
share of images where the two readings are identical, and the CER of the
truth on those images.
usage: score.py DATA_DIR m29.jsonl teacher.jsonl OUT.json
"""
import json
import pathlib
import re
import sys
import unicodedata
from collections import defaultdict


def lev(a, b):
    prev = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        cur = [i]
        for j, y in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (x != y)))
        prev = cur
    return prev[-1]


def norm(s):
    s = unicodedata.normalize("NFC", s).replace("\u2019", "'")
    return "\n".join(" ".join(l.split()) for l in s.strip().splitlines() if l.strip())


def fold(s):
    s = unicodedata.normalize("NFD", norm(s).lower())
    s = "".join(c for c in s if not unicodedata.combining(c))
    return " ".join(re.sub(r"[^\w\s]", " ", s).split())


def errors(truth, hyp):
    t, h = norm(truth), norm(hyp)
    return {"c": lev(t, h), "n": len(t), "w": lev(t.split(), h.split()), "nw": len(t.split()),
            "f": lev(fold(t), fold(h)), "nf": len(fold(t))}


data, m29, teacher, out = sys.argv[1:5]
truth = {}
for index in sorted(pathlib.Path(data).glob("*/*/*/index.jsonl")):
    for row in map(json.loads, open(index)):
        style = "population" if row["writer"].startswith("population") else "engine"
        truth[(index.parents[2].name, row["path"])] = {
            "text": row["text"], "hand": row["hand"], "language": index.parent.name,
            "ruling": row["paper"]["ruling"], "style": style, "unit": row["unit"]}
reads = {name: {(r["set"], r["path"]): r for r in map(json.loads, open(f))}
         for name, f in (("m2.9", m29), ("teacher", teacher))}
keys = sorted(k for k in truth if all(k in r for r in reads.values()))
groups = defaultdict(lambda: defaultdict(lambda: defaultdict(int)))
rows = []
for k in keys:
    t = truth[k]
    e = {name: errors(t["text"], reads[name][k]["text"]) for name in reads}
    agree = norm(reads["m2.9"][k]["text"]) == norm(reads["teacher"][k]["text"])
    rows.append({"set": k[0], "path": k[1], **{f"{n}_cer": e[n]["c"] / max(e[n]["n"], 1) for n in e},
                 "agree": agree, "teacher_seconds": reads["teacher"][k].get("seconds")})
    labels = ["all", f"set={k[0]}", f"set={k[0]}|hand={t['hand']}", f"language={t['language']}",
              f"unit={t['unit']}|style={t['style']}"]
    for g in labels:
        G = groups[g]
        G["_"]["images"] += 1
        G["_"]["agree"] += agree
        for n in e:
            for f, v in e[n].items():
                G[n][f] += v
            G[n]["exact"] += e[n]["c"] == 0
            G[n]["cap"] += min(e[n]["c"], e[n]["n"])
            G[n]["runaway"] += len(norm(reads[n][k]["text"])) > 2 * len(norm(t["text"]))
        if not agree:
            G["_"]["dis"] += 1
            G["_"]["dis_teacher_right"] += e["teacher"]["c"] == 0
            G["_"]["dis_m29_right"] += e["m2.9"]["c"] == 0
        if agree:
            G["_"]["agree_c"] += e["teacher"]["c"]
            G["_"]["agree_n"] += e["teacher"]["n"]
        # Filter view: teacher fails (CER > 0.2) on the truth.
        G["_"]["teacher_flag"] += e["teacher"]["c"] / max(e["teacher"]["n"], 1) > 0.2
        G["_"]["m29_flag"] += e["m2.9"]["c"] / max(e["m2.9"]["n"], 1) > 0.2
summary = {}
for g, G in sorted(groups.items()):
    s = {"images": G["_"]["images"], "agree": G["_"]["agree"] / G["_"]["images"],
         "cer_when_agree": G["_"]["agree_c"] / G["_"]["agree_n"] if G["_"]["agree_n"] else None,
         "teacher_flag_rate": G["_"]["teacher_flag"] / G["_"]["images"],
         "m29_flag_rate": G["_"]["m29_flag"] / G["_"]["images"],
         "disagree": G["_"]["dis"], "disagree_teacher_exact": G["_"]["dis_teacher_right"],
         "disagree_m29_exact": G["_"]["dis_m29_right"]}
    for n in reads:
        x = G[n]
        s[n] = {"cer": x["c"] / x["n"], "wer": x["w"] / x["nw"], "cer_folded": x["f"] / x["nf"],
                "cer_capped": x["cap"] / x["n"], "runaway": x["runaway"],
                "exact": x["exact"] / G["_"]["images"]}
    summary[g] = s
json.dump({"summary": summary, "rows": rows}, open(out, "w"), indent=1, ensure_ascii=False)
print(f"{'group':52} {'n':>4} | {'m2.9 CER':>8} {'cap':>6} {'WER':>6} {'fold':>6} | {'teach CER':>9} {'cap':>6} {'WER':>6} {'fold':>6} {'run':>3} {'flag':>5} | {'agree':>5} {'cer|ag':>6} {'dis T/M':>8}")
for g, s in summary.items():
    a, b = s["m2.9"], s["teacher"]
    ca = "-" if s["cer_when_agree"] is None else f"{s['cer_when_agree']:.3f}"
    dis = f"{s['disagree_teacher_exact']}/{s['disagree_m29_exact']}"
    print(f"{g:52} {s['images']:>4} | {a['cer']:8.3f} {a['cer_capped']:6.3f} {a['wer']:6.3f} {a['cer_folded']:6.3f} | {b['cer']:9.3f} {b['cer_capped']:6.3f} {b['wer']:6.3f} {b['cer_folded']:6.3f} {b['runaway']:>3} {s['teacher_flag_rate']:5.2f} | {s['agree']:5.2f} {ca:>6} {dis:>8}")
