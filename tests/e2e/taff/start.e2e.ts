import { test } from '@e2e-dev/web';
import { expect } from 'e2e';
import { openTaff } from './taffMock';

const calls = (page: any, cmd: string) => page.evaluate(`window.__taff.calls.filter((c) => c.cmd === '${cmd}').map((c) => c.args)`);
const shots = async (page: any, name: string) => {
  for (const theme of ['light', 'dark']) {
    await page.evaluate(`document.documentElement.setAttribute('data-theme', '${theme}')`);
    await page.waitForTimeout(250);
    await page.screenshot({ path: `.e2e/shots/start-${name}-${theme}.png` });
  }
  await page.evaluate("document.documentElement.setAttribute('data-theme', 'light')");
};

test('First launch: a choice, a subscription, then an example with its request already written', async ({ app, screen }) => {
  const page = await openTaff(app, { newcomer: true });
  await expect(screen.getByText('Que faire avec Claake ?')).toBeVisible();
  await shots(page, 'choice');
  await screen.getByText('Travailler sur mes documents').tap();

  await expect(screen.getByText('Bonjour, je suis Claaky')).toBeVisible();
  await expect(screen.getByText('Avec ton abonnement ChatGPT.')).toBeVisible();
  // The three services are in sight, without scrolling inside the box.
  const box = (await page.locator('.taff-start__account').boundingBox())!;
  const last = (await page.locator('.taff-start__account .settings-pane__body > *').nth(2).boundingBox())!;
  expect(last.height > 40 && last.y + last.height <= box.y + box.height).toBe(true);
  // One subject at a time: no other setting around.
  expect(await page.locator('.settings-pane__nav').count()).toBe(0);
  await shots(page, 'account');

  await page.evaluate('window.__taff.connect()');
  await expect(screen.getByText('Ton premier résultat')).toBeVisible();
  await screen.getByText('Je gère un secrétariat').tap();
  await shots(page, 'examples');
  await screen.getByText('Remplir un courrier').tap();

  await expect(screen.getByText('Exemple administration', { exact: true }).first()).toBeVisible();
  expect(await calls(page, 'taff_create_example')).toEqual([{ job: 'administration', lang: 'fr' }]);
  await page.waitForFunction(() => document.querySelector('textarea')?.value.includes('Mme Awa Diallo'));

  // Never again, even after a restart.
  await page.reload();
  await page.locator('.taff-side').waitFor();
  expect(await page.locator('.taff-start').count()).toBe(0);
});

test('First launch: the example can be skipped, and asked for later', async ({ app, screen }) => {
  const page = await openTaff(app, { newcomer: true });
  await screen.getByText('Travailler sur mes documents').tap();
  await screen.getByText('Commencer sans exemple').tap();
  await expect(screen.getByText('On travaille sur quoi ?')).toBeVisible();
  await page.evaluate('window.__taff.connect()');

  await page.locator('[aria-label="Nouveau projet"]').first().click();
  await page.locator('.taff-dialog').waitFor();
  await page.screenshot({ path: '.e2e/shots/start-dialog.png' });
  await screen.getByText('Partir d\'un exemple prêt').tap();
  await expect(screen.getByText('Ton premier résultat')).toBeVisible();
});

test('First launch: a developer goes straight to the code', async ({ app, screen }) => {
  const page = await openTaff(app, { newcomer: true });
  await screen.getByText('Programmer', { exact: true }).tap();
  await page.locator('.app-code').waitFor();
  await page.reload();
  await page.locator('.app-code').waitFor();
  expect(await page.locator('.taff-start').count()).toBe(0);
});
