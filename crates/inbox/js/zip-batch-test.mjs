// Exercise the shipped ZIP intake handlers with a delayed upload and fake controls.
// Usage: node crates/inbox/js/zip-batch-test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const script = readFileSync(new URL('../assets/app.js', import.meta.url), 'utf8');
const start = script.indexOf('let pendingZips =');
const end = script.indexOf('async function send(', start);
assert.ok(start > 0 && end > start);
const fields = {};
const $ = id => fields[id] ??= { value: '', replaceChildren() {} };
const uploads = [];
const raw = [];
let finish;
const { stageFiles, clearBatch, submitBatch } = new Function('$', 'el', 't', 'send', 'rawForm', `
  const signedIn = true, csrf = 'test';
  ${script.slice(start, end)}
  return { stageFiles, clearBatch, submitBatch };
`)($, () => {}, key => key, (files, sender) => {
  uploads.push({ files, sender });
  return new Promise(resolve => { finish = resolve; });
}, file => raw.push(file));

const submit = () => submitBatch({ preventDefault() {} });
const first = { name: 'one.zip' };
const second = { name: 'two.zip' };
const ink = { name: 'sample.inkml' };
await stageFiles([first, ink]);
assert.deepEqual(raw, [ink]);
assert.equal(uploads.length, 0);
assert.equal($('submit-zips').textContent, 'sendWithout');
$('sender-from').value = 'writer@example.org';
clearBatch();
await submit();
assert.equal(uploads.length, 0);
assert.equal($('sender-from').value, '');

await stageFiles([first]);
await stageFiles([second]);
assert.equal(uploads.length, 0);
$('sender-from').value = 'writer@example.org';
$('sender-received').value = '2026-01-02';
$('sender-subject').value = 'Example';
$('sender-notice').value = '1.1';
const sending = submit();
await stageFiles([first]);
await submit();
assert.equal(uploads.length, 1, 'another submit cannot start a second batch in flight');
assert.deepEqual(uploads[0], {
  files: [first, second],
  sender: { from: 'writer@example.org', received: '2026-01-02', subject: 'Example', notice: '1.1' },
});
finish();
await sending;
const next = submit();
assert.deepEqual(uploads[1].sender, { from: '', received: '', subject: '', notice: '1.1' });
finish();
await next;
console.log('ZIP selection, cancellation and sender isolation passed');
