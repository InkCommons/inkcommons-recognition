// Feed the synthetic Rust smoke example on stdin. All routes are local.
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { chromium } = require('playwright');
const dir = process.argv[2];
const fixture = JSON.parse(readFileSync(0));
const wasm = readFileSync(dir + '/recognizer.wasm').toString('base64');
const origin = 'https://writer.test';

async function test(browser) {
    const context = await browser.newContext({ offline: true });
    const unexpected = [];
    await context.route('**/*', route => {
        const url = route.request().url();
        if (url === origin + '/') return route.fulfill({ contentType: 'text/html', body: '<title>Writer</title>' });
        for (const name of ['recognizer.mjs', 'persistence.mjs']) {
            if (url === origin + '/' + name) {
                return route.fulfill({ contentType: 'text/javascript', path: dir + '/' + name });
            }
        }
        unexpected.push(url);
        return route.abort();
    });
    async function tab() {
        const page = await context.newPage();
        await page.goto(origin);
        await page.evaluate(async ({ wasm, fixture }) => {
            const { createRecognizer } = await import('/recognizer.mjs');
            const storage = await import('/persistence.mjs');
            const module = await WebAssembly.compile(Uint8Array.fromBase64(wasm));
            const weights = Uint8Array.from(fixture.weights);
            const alphabet = new TextEncoder().encode(fixture.alphabet);
            const create = async () => (await createRecognizer(module, { weights, alphabet })).createAdapter();
            const writer = await create();
            weights[weights.length - 1] ^= 1;
            const upgraded = await create();
            Object.assign(globalThis, {
                writer, upgraded, storage, store: await storage.openAdapterStore(),
                async train(text) {
                    await writer.addConfirmed(fixture.xml, text);
                    await writer.update();
                    return revision();
                },
                async revision() { return (await writer.recognizeInkML(fixture.xml)).model.version; },
            });
        }, { wasm, fixture });
        return page;
    }
    const a = await tab();
    const b = await tab();
    assert.deepEqual(await a.evaluate(() => store.list()), []);
    assert.equal(await a.evaluate(() => store.load('one', writer)), null);
    const cdp = await context.newCDPSession(a);
    await cdp.send('Storage.overrideQuotaForOrigin', { origin, quotaSize: 512 * 1024 });
    const first = await a.evaluate(() => train('é'));
    const v1 = await a.evaluate(() => store.save('one', writer, null));
    assert.equal(await b.evaluate(() => store.load('one', writer)), v1);
    assert.equal(await b.evaluate(() => revision()), first);
    assert.equal(await b.evaluate(() => store.load('one', upgraded)), null);
    assert.equal(await b.evaluate(async () => {
        const file = await storage.exportAdapterFile(writer);
        return storage.importAdapterFile(upgraded, file).then(() => false, e => /incompatible/.test(e.message));
    }), true);

    // One of two simultaneous writers must see a conflict.
    const tabs = [a, b];
    const revisions = await Promise.all(tabs.map((p, i) => p.evaluate(t => train(t), i ? 'a' : 'é')));
    assert.notEqual(revisions[0], revisions[1]);
    const results = await Promise.all(tabs.map(p => p.evaluate(
        v => store.save('one', writer, v).catch(e => e.name), v1)));
    const winner = results.findIndex(Number.isInteger);
    assert.equal(results[1 - winner], 'VersionError');
    const v2 = results[winner];
    assert.ok(v2 > v1);
    assert.equal(await a.evaluate(v => store.delete({
        profile: 'one', baseHash: writer.baseHash, version: v,
    }).catch(e => e.name), v1), 'VersionError');

    // Chromium caches available space. Exceed the original allowance to
    // force a fresh quota check before testing the actual replacement.
    await cdp.send('Storage.overrideQuotaForOrigin', { origin, quotaSize: 1 });
    await a.evaluate(async () => {
        const open = indexedDB.open('inkcommons-writer');
        globalThis.db = await new Promise((resolve, reject) => {
            open.onsuccess = () => resolve(open.result);
            open.onerror = () => reject(open.error);
        });
        const tx = db.transaction('adapters', 'readwrite');
        tx.objectStore('adapters').add({ padding: new Uint8Array(1024 * 1024) });
        await new Promise(resolve => { tx.onabort = tx.oncomplete = resolve; });
    });
    assert.equal(await a.evaluate(v => store.save('one', writer, v).catch(e => e.name), v2),
        'QuotaExceededError');
    await cdp.send('Storage.overrideQuotaForOrigin', { origin });
    assert.equal(await a.evaluate(() => store.load('one', writer, { previous: true })), v2);
    assert.equal(await a.evaluate(() => revision()), first);
    assert.equal(await a.evaluate(() => store.load('one', writer)), v2);
    assert.equal(await a.evaluate(() => revision()), revisions[winner]);

    // Damage the stored payload outside the API. A failed load preserves
    // the live reader and leaves the rollback snapshot available.
    await a.evaluate(async version => {
        const tx = db.transaction('adapters', 'readwrite');
        const records = tx.objectStore('adapters');
        const request = records.get(version);
        request.onsuccess = () => {
            request.result.bytes[84] ^= 1;
            records.put(request.result);
        };
        await new Promise((resolve, reject) => {
            tx.oncomplete = resolve;
            tx.onabort = () => reject(tx.error);
        });
        db.close();
    }, v2);
    assert.match(await a.evaluate(() => store.load('one', writer).catch(e => e.message)), /checksum/);
    assert.equal(await a.evaluate(() => revision()), revisions[winner]);
    assert.equal(await a.evaluate(() => store.load('one', writer, { previous: true })), v2);
    assert.equal(await a.evaluate(() => revision()), first);

    // Old and new bases coexist. Delete the old record and its backup only.
    await b.evaluate(() => store.save('one', upgraded, null));
    const entries = await a.evaluate(() => store.list());
    assert.equal(entries.length, 2);
    const old = entries.find(e => e.version === v2);
    assert.deepEqual(old, { version: v2, profile: 'one', baseHash: await a.evaluate(() => writer.baseHash) });
    await a.evaluate(entry => store.delete(entry), old);
    assert.equal(await b.evaluate(() => store.load('one', writer)), null);
    assert.equal(await b.evaluate(() => store.load('one', writer, { previous: true })), null);
    assert.ok(await b.evaluate(() => store.load('one', upgraded)));
    assert.ok(await a.evaluate(() => store.save('one', writer, null)) > v2);
    assert.equal(await b.evaluate(v => store.save('one', writer, v).catch(e => e.name), v2), 'VersionError');
    await a.evaluate(async () => {
        for (const entry of await store.list()) await store.delete(entry);
        store.close();
    });
    assert.deepEqual(await b.evaluate(() => store.list()), []);
    assert.deepEqual(unexpected, []);
    console.log('IndexedDB writer tests passed in Chromium', browser.version());
}

(async () => {
    const browser = await chromium.launch();
    try { await test(browser); } finally { await browser.close(); }
})();
