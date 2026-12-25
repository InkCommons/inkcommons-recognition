#!/usr/bin/env python3
"""Ask a teacher served by llama-server (OpenAI-compatible API) to read
every rendered image of the pilot. Images only: no truth, no ink, no mask.
usage: teacher.py URL DATA_DIR OUT.jsonl [--limit-pages N]
"""
import base64
import json
import pathlib
import sys
import time
import urllib.request

url, data, out = sys.argv[1:4]
data = pathlib.Path(data)
PROMPT = ("Transcribe the handwritten text in this image exactly, character by character, "
          "keeping accents, capitals and punctuation. The text is French or English. "
          "Write one output line per handwritten line. Output only the transcription.")
done = set()
if pathlib.Path(out).exists():
    done = {(r["set"], r["path"]) for r in map(json.loads, open(out))}
with open(out, "a") as w:
    for index in sorted(data.glob("*/*/*/index.jsonl")):
        corpus = index.parents[2]
        for row in map(json.loads, open(index)):
            if (corpus.name, row["path"]) in done:
                continue
            png = base64.b64encode((corpus / row["path"]).read_bytes()).decode()
            body = {"messages": [{"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": f"data:image/png;base64,{png}"}},
                {"type": "text", "text": PROMPT}]}],
                "temperature": 0, "max_tokens": 400}
            req = urllib.request.Request(url + "/v1/chat/completions", json.dumps(body).encode(),
                                         {"Content-Type": "application/json"})
            t = time.time()
            reply = json.load(urllib.request.urlopen(req, timeout=1800))
            text = reply["choices"][0]["message"]["content"].strip()
            w.write(json.dumps({"set": corpus.name, "path": row["path"], "text": text,
                                "seconds": round(time.time() - t, 1),
                                "usage": reply.get("usage")}, ensure_ascii=False) + "\n")
            w.flush()
