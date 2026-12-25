#ifndef INKCOMMONS_H
#define INKCOMMONS_H

/* C interface to InkCommons recognition, version 1. See README.md.
 *
 * Every request and every reply is UTF-8 JSON. Requests are borrowed for
 * the duration of the call. Replies are owned by the library: release each
 * one exactly once with inkcommons_reply_free, on success and on error. */

#include <stddef.h>
#include <stdint.h>

#define INKCOMMONS_ABI_VERSION 1

enum {
    INKCOMMONS_OK = 0,
    INKCOMMONS_INVALID_ARGUMENT = 1, /* null pointer, or a request that is not UTF-8 */
    INKCOMMONS_INVALID_REQUEST = 2,  /* JSON that does not match the request schema */
    INKCOMMONS_UNSUPPORTED_VERSION = 3,
    INKCOMMONS_FAILED = 4, /* model files, ink or recognition error */
    INKCOMMONS_PANIC = 5
};

typedef struct InkcommonsEngine InkcommonsEngine;

/* INKCOMMONS_ABI_VERSION of the loaded library. Check it before any call. */
uint32_t inkcommons_abi_version(void);

/* Load the model files named by the request. On INKCOMMONS_OK, *engine
 * holds a new engine. Release it with inkcommons_engine_free. An engine is
 * immutable: recognition calls may share it across threads.
 *
 * Every call below writes *reply and *reply_len, unless an output pointer
 * is null (INKCOMMONS_INVALID_ARGUMENT). On success the reply is the result
 * JSON; otherwise it is {"error": "message"}. */
int32_t inkcommons_engine_load(const uint8_t *request, size_t request_len,
                               InkcommonsEngine **engine, uint8_t **reply,
                               size_t *reply_len);

/* Read one line or word: a recognition result v1 (docs/spec/recognition-result.md). */
int32_t inkcommons_recognize_text(const InkcommonsEngine *engine,
                                  const uint8_t *request, size_t request_len,
                                  uint8_t **reply, size_t *reply_len);

/* Read every stroke as one formula: a maths result v1 (docs/spec/math-result.md).
 * With "systems": true, a braced system of equations gives a maths system
 * result v1 instead (docs/spec/math-system.md); check "kind". */
int32_t inkcommons_recognize_math(const InkcommonsEngine *engine,
                                  const uint8_t *request, size_t request_len,
                                  uint8_t **reply, size_t *reply_len);

/* Page analysis without a model: text lines, words, drawings, maths
 * regions and unresolved strokes. engine may be null. */
int32_t inkcommons_analyze_page(const InkcommonsEngine *engine,
                                const uint8_t *request, size_t request_len,
                                uint8_t **reply, size_t *reply_len);

/* Synthetic ink from a hand of the Cursive engine, or from a style profile
 * fitted to the engine ("profile" in place of "hand"), any text length: one
 * InkCommons InkML profile v1 document with per-letter truth spans. Added
 * in ABI version 1 after the first functions: look the symbol up before
 * use. engine may be null. */
int32_t inkcommons_synthesize(const InkcommonsEngine *engine,
                              const uint8_t *request, size_t request_len,
                              uint8_t **reply, size_t *reply_len);

/* Compare one line of ink with a hand of the Cursive engine: a gesture
 * report v4 (docs/spec/gesture-report.md). With "spans" the links are
 * given and engine may be null; without them the text is aligned with the
 * engine's text model. Added in ABI version 1 after the first functions:
 * look the symbol up before use. */
int32_t inkcommons_compare_gesture(const InkcommonsEngine *engine,
                                   const uint8_t *request, size_t request_len,
                                   uint8_t **reply, size_t *reply_len);

/* The style profile v1 of one writer (schema/style-profile.v1.json), from
 * samples of ink and text: each text is aligned to its ink with the
 * engine's text model. A profile is personal data. Added in ABI version 1
 * after the first functions: look the symbol up before use. */
int32_t inkcommons_style_profile(const InkcommonsEngine *engine,
                                 const uint8_t *request, size_t request_len,
                                 uint8_t **reply, size_t *reply_len);

/* Pool individual style profiles into a population profile, with its
 * export from 5 writers and per-measure comparisons of writers with it.
 * engine may be null. Added in ABI version 1 after the first functions:
 * look the symbol up before use. */
int32_t inkcommons_style_population(const InkcommonsEngine *engine,
                                    const uint8_t *request, size_t request_len,
                                    uint8_t **reply, size_t *reply_len);

/* Pass NULL or an engine exactly once, after its last call. */
void inkcommons_engine_free(InkcommonsEngine *engine);

/* Pass NULL or an unmodified reply and its length exactly once. */
void inkcommons_reply_free(uint8_t *reply, size_t reply_len);

#endif
