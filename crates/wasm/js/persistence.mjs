// Optional local storage for writer adapters (ADR 0018). Never opened on import.
import { MAX_ADAPTER_BYTES } from './recognizer.mjs';

export async function exportAdapterFile(writer) {
    return new File([await writer.exportBytes()], 'writer.icwa', {
        type: 'application/vnd.inkcommons.writer-adapter', lastModified: 0,
    });
}

export async function importAdapterFile(writer, file) {
    if (!(file instanceof Blob)) throw new TypeError('expected an adapter file');
    if (file.size > MAX_ADAPTER_BYTES) throw new RangeError('writer adapter too large');
    await writer.importBytes(new Uint8Array(await file.arrayBuffer()));
}

function requestResult(request) {
    return new Promise((resolve, reject) => {
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
    });
}

// Await only IndexedDB requests inside run. A successful request can still
// be rolled back at commit, for example when the origin runs out of space.
async function transaction(db, mode, run) {
    const tx = db.transaction('adapters', mode);
    const done = new Promise(resolve => { tx.oncomplete = tx.onabort = resolve; });
    let result;
    try {
        result = await run(tx.objectStore('adapters'));
    } catch (error) {
        try { tx.abort(); } catch { /* already aborted */ }
        await done;
        throw error;
    }
    const event = await done;
    if (event.type === 'abort') throw tx.error ?? new DOMException('Storage aborted', 'AbortError');
    return result;
}

function lookup(store, profile, baseHash) {
    if (typeof profile !== 'string' || !profile.length || profile.length > 128) {
        throw new TypeError('expected a local profile key');
    }
    return requestResult(store.index('identity').get([profile, baseHash]));
}

function checkVersion(record, expected) {
    if ((record?.version ?? null) !== expected) {
        throw new DOMException('Stale writer adapter version', 'VersionError');
    }
}

export async function openAdapterStore() {
    const open = indexedDB.open('inkcommons-writer', 1);
    open.onupgradeneeded = () => {
        const store = open.result.createObjectStore('adapters', {
            keyPath: 'version', autoIncrement: true,
        });
        store.createIndex('identity', ['profile', 'baseHash'], { unique: true });
    };
    const db = await requestResult(open);
    db.onversionchange = () => db.close();

    return {
        async save(profile, writer, expectedVersion) {
            const { baseHash } = writer;
            const bytes = await writer.exportBytes();
            return transaction(db, 'readwrite', async store => {
                const old = await lookup(store, profile, baseHash);
                checkVersion(old, expectedVersion);
                // Replace with a fresh key, even when the head is unchanged.
                if (old) await requestResult(store.delete(old.version));
                return requestResult(store.add({ profile, baseHash, bytes, previous: old?.bytes }));
            });
        },

        async load(profile, writer, { previous = false } = {}) {
            const record = await transaction(db, 'readonly',
                store => lookup(store, profile, writer.baseHash));
            if (!record || (previous && !record.previous)) return null;
            await writer.importBytes(previous ? record.previous : record.bytes);
            return record.version;
        },

        async list() {
            return transaction(db, 'readonly', store => new Promise((resolve, reject) => {
                const entries = [];
                const request = store.index('identity').openKeyCursor();
                request.onerror = () => reject(request.error);
                request.onsuccess = () => {
                    const cursor = request.result;
                    if (!cursor) return resolve(entries);
                    const [profile, baseHash] = cursor.key;
                    entries.push({ profile, baseHash, version: cursor.primaryKey });
                    cursor.continue();
                };
            }));
        },

        async delete({ profile, baseHash, version }) {
            return transaction(db, 'readwrite', async store => {
                const old = await lookup(store, profile, baseHash);
                checkVersion(old, version);
                if (old) await requestResult(store.delete(old.version));
            });
        },

        close() { db.close(); },
    };
}
