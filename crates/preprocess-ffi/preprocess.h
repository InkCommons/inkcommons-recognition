#ifndef INKCOMMONS_PREPROCESS_H
#define INKCOMMONS_PREPROCESS_H

#include <stddef.h>
#include <stdint.h>

typedef struct {
    uint32_t version; /* 1 */
    float step;       /* positive, default 0.05 */
    float baseline;   /* dy/dx, default 0 */
    float slant;      /* dx/dy after baseline correction, default 0 */
} InkFeatureConfig;

typedef struct {
    const float (*rows)[3];         /* dx, dy, stroke_start */
    const uint32_t (*index_map)[2]; /* zero-based original stroke, point */
    size_t len;                     /* number of rows in each array */
    void *owner;
} InkFeatures;

enum {
    INK_OK = 0,
    INK_INVALID_INPUT = 1, /* pointers, counts or offsets */
    INK_UNSUPPORTED_VERSION = 2,
    INK_INVALID_CONFIG = 3, /* non-finite parameters or non-positive step */
    INK_NON_FINITE_POINT = 4,
    INK_TOO_LARGE = 5, /* source indices, numeric overflow or > 1,000,000 rows */
    INK_PANIC = 6,
    INK_INVALID_PROFILE = 7,
    INK_MISSING_TRUTH = 8
};

/* Borrow point_count consecutive (x,y) pairs and stroke_count + 1 offsets.
 * Offsets count points, start at 0, never decrease and end at point_count.
 * Equal offsets represent an empty stroke. For no strokes pass offsets = {0}.
 * Only xy may be NULL, and only for zero points. Keep arrays alive, aligned
 * and unchanged throughout the call. Supply separate writable storage for out.
 * On error or empty success, a valid out is cleared. Otherwise Rust owns both
 * read-only arrays until inkcommons_preprocess_free(out.owner). */
int32_t inkcommons_preprocess(const float (*xy)[2], size_t point_count,
                              const uint32_t *offsets, size_t offset_count,
                              InkFeatureConfig config, InkFeatures *out);

/* Pass NULL or an unmodified owner exactly once after the last array access. */
void inkcommons_preprocess_free(void *owner);

typedef struct {
    const uint32_t (*pieces)[3]; /* zero-based stroke, first point, end point */
    size_t len;
    void *owner;
} InkPieces;

/* Delayed-mark writing order (docs/spec/delayed-marks.md) for the same input
 * as inkcommons_preprocess. Mode 0 keeps the order, 1 moves whole strokes,
 * 2 also splits hosts; other modes return INK_INVALID_CONFIG. The pieces
 * cover every point once. Concatenate them to train in recognition order.
 * Release with inkcommons_mark_order_free(out.owner). */
int32_t inkcommons_mark_order(const float (*xy)[2], size_t point_count,
                              const uint32_t *offsets, size_t offset_count,
                              uint32_t mode, InkPieces *out);

/* Pass NULL or an unmodified InkPieces owner exactly once. */
void inkcommons_mark_order_free(void *owner);

typedef struct {
    const uint8_t *bytes;
    size_t len;
} InkText;

/* A profile v2 group with its own annotations (docs/spec/inkml-profile.md).
 * Absent values have NULL bytes; an empty truth has non-NULL bytes. */
typedef struct {
    uint32_t first_stroke, end_stroke; /* zero-based, half-open, never empty */
    InkText id, truth, language, direction, source;
} InkGroup;

typedef struct {
    const float (*xy)[2];
    size_t point_count;
    const uint32_t *offsets;
    size_t offset_count;
    InkText truth, hand, language, direction;
    uint32_t version; /* profile version, 1 or 2 */
    const InkGroup *groups; /* document order, inner after outer; NULL if none */
    size_t group_count; /* 0 in v1 */
    void *owner;
} InkSample;

/* Borrow len immutable UTF-8 bytes for the call. Supply separate writable out.
 * Read a labelled v1 or v2 profile. Offsets and points match inkcommons_preprocess.
 * Strings are UTF-8 without terminators. Missing hand, language and direction
 * have length 0. Direction is ltr, rtl, vertical-rl or vertical-lr (ADR 0040).
 * Truth, language and direction are document values. A v2 group value of
 * the same type replaces them for its strokes, the innermost group first.
 * A valid out is cleared on error. Release all buffers together after reading. */
int32_t inkcommons_read_inkml(const uint8_t *xml, size_t len, InkSample *out);

/* Pass NULL or an unmodified InkSample owner exactly once. */
void inkcommons_sample_free(void *owner);

#endif
