import assert from 'node:assert/strict';
import test from 'node:test';
import middleware, { wantsMarkdown } from '../middleware.js';

test('Markdown goes only to clients that ask for it at least as much as HTML', () => {
  for (const [accept, expected] of [
    ['text/markdown', true],
    ['text/markdown, text/html;q=0.8', true],
    ['text/markdown, text/html, */*;q=0.1', true],
    ['text/html, text/markdown;q=0.5', false],
    ['text/markdown;q=0', false],
    ['text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8', false],
    ['*/*', false],
    ['', false],
  ]) assert.equal(wantsMarkdown(accept), expected, accept);
});

test('pages are rewritten and everything else passes through', async () => {
  const ask = (path, accept) => middleware(new Request(`https://x.test${path}`, { headers: { accept } }));
  assert.match((await ask('/', 'text/markdown')).headers.get('x-middleware-rewrite'), /\/index\.md$/);
  assert.match((await ask('/about/', 'text/markdown')).headers.get('x-middleware-rewrite'), /\/about\.md$/);
  assert.equal((await ask('/', 'text/html')).headers.get('x-middleware-next'), '1');
  assert.equal((await ask('/llms.txt', 'text/markdown')).headers.get('x-middleware-next'), '1');
});
