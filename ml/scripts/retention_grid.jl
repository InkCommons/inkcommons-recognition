# Synthetic counts per 3,465-example epoch. Keep the M2.4c length buckets.
const RETENTION_GRID = [
    "words"   => (unit="word", fr=578, en=577, rate=0.001f0),
    "lines"   => (unit="line", fr=578, en=577, rate=0.001f0),
    "half"    => (unit="line", fr=866, en=866, rate=0.001f0),
    "twothirds" => (unit="line", fr=1155, en=1155, rate=0.001f0),
    "french"  => (unit="line", fr=770, en=385, rate=0.001f0),
    "lighter" => (unit="any", total=1155, rate=0.0007f0),
]
