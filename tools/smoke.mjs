// Walks through every page of the interface on sample data. Run through drive.mjs with headless Chrome
// while tools/serve.mjs is running. Throws on the first thing that is wrong.
export default async ({ run, until, wait, send }) => {
  const check = (ok, what) => { if (!ok) throw new Error(what); console.log('ok', what); };
  const go = async (n) => { await run(`document.querySelectorAll('.page')[${n}].click()`); await wait(250); };
  const text = (s) => run(`document.querySelector('${s}')?.innerText ?? ''`);
  const answer = async () => { await run(`document.querySelector('dialog button.main').click()`); await wait(200); };
  for (const [width, height] of [[1180, 780], [860, 560], [390, 780]]) {
    await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: width < 500 });
    await send('Page.navigate', { url: 'http://localhost:4823/app/' });
    await until(`!!document.querySelector('.drives button')`, 5000);
    await run(`document.querySelector('.drives button').click()`);
    await until(`!!document.querySelector('.sign')`, 8000);
    for (let n = 0; n < 7; n++) {
      await go(n);
      check(await run(`!!document.querySelector('main h1') && document.documentElement.scrollWidth <= innerWidth`), `${width}px page ${n} fits: ${await text('main h1')}`);
    }
  }
  await go(1);
  check(await run(`document.querySelector('#g-spotify').disabled && !document.querySelector('#g-spotify').checked`), 'an open app\u2019s cache can\u2019t be picked');
  await go(2);
  check(await run(`document.querySelectorAll('.item input:checked').length === 0`), 'no personal file is picked for you');
  await run(`document.querySelector('#i-0').click()`); await wait(200);
  await run(`document.querySelector('.dock button').click()`); await wait(200);
  check((await text('dialog')).includes('Lisbon'), 'the question names what will go');
  await run(`document.querySelector('dialog button').click()`); await wait(200);
  check(await run(`!!document.querySelector('#i-0')`), 'Cancel removes nothing');
  await run(`document.querySelector('.dock button').click()`); await wait(200); await answer();
  await until(`document.querySelector('dialog').open && document.querySelector('dialog h2').textContent.includes('Recycle Bin')`, 5000); await answer();
  await go(6); await run(`[...document.querySelectorAll('.item button')].find(b => b.textContent === 'Put back').click()`); await wait(300);
  await go(2); check((await text('main')).includes('Lisbon'), 'Put back brings a file back');
  await go(3); await run(`document.querySelector('[aria-label="Uninstall Android Studio"]').click()`); await wait(200); await answer();
  await until(`document.querySelector('dialog').open && document.querySelector('dialog h2').textContent.includes('is gone')`, 5000);
  check((await text('dialog')).includes('Android SDK'), 'uninstalling points to what was left'); await answer();
  await wait(300);
  check((await text('.dock')).includes('2 items'), 'the leftovers are picked on the Developer page');
  await go(5); await run(`[...document.querySelectorAll('.item .link')].find(b => b.textContent === 'Go to Programs').click()`); await wait(300);
  check((await text('main h1')) === 'Programs', 'folder advice leads to the right page');
};
