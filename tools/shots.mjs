// Makes the website's and README's pictures from the demo. Run through drive.mjs with headless Chrome.
export default async ({ run, until, send, wait }) => {
  const { writeFileSync } = await import('node:fs');
  const size = (width, height, scale) => send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile: false });
  const save = async (file) => { await wait(1300); const { result } = await send('Page.captureScreenshot', { format: 'png' }); writeFileSync(new URL(`../${file}`, import.meta.url), Buffer.from(result.data, 'base64')); };
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
  await size(1180, 620, 2);
  await send('Page.navigate', { url: 'http://localhost:4823/app/' });
  await until(`!!document.querySelector('.drives button')`);
  await run(`document.querySelector('.drives button').click()`);
  await until(`!!document.querySelector('.sign')`);
  await size(1180, 780, 1.5); await save('site/img/overview.png');
  await size(1180, 620, 2);
  await run(`document.querySelectorAll('.page')[3].click()`); await save('site/img/programs.png');
  await send('Page.navigate', { url: 'http://localhost:4823/' });
  await size(1200, 630, 1); await wait(600);
  await run(`document.documentElement.style.overflow = 'hidden'; document.querySelector('.bar nav').style.display = 'none'; document.querySelector('.under .button').style.display = 'none'; document.querySelector('.fine').style.display = 'none'`);
  await wait(2200); await save('site/img/share.png');
};
