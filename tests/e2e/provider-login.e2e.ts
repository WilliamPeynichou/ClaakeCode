import { test, surfaceOf } from '@e2e-dev/web';
import { expect } from 'e2e';
import { engine } from './engine';
import { installTauriMock } from './tauriMock';

const LINK = 'https://claude.ai/oauth/authorize?state=essai';

async function openProviders(app: any, browser: any, screen: any, login: 'noPort' | 'noBrowser') {
  await app.open('/');
  const page = surfaceOf(engine)!.page();
  await page.addInitScript({
    content: `var __name = (f) => f; (${installTauriMock.toString()})(${JSON.stringify({ login })});
      window.__copied = []; Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (text) => { window.__copied.push(text); } } });`,
  });
  await page.reload();
  await expect(screen.getByText('Classic chat')).toBeVisible();
  await browser.locator('[title="Réglages"]').first().tap();
  await page.locator('.settings-pane__nav-item', { hasText: 'Fournisseurs' }).click();
  const card = page.locator('.settings-pane__provider-card', { hasText: 'compte Claude' });
  await card.locator('button', { hasText: 'Connecter' }).click();
  return { page, card };
}

test('Providers: when a sign-in cannot start, its card keeps saying why', async ({ app, browser, screen }) => {
  const { page, card } = await openProviders(app, browser, screen, 'noPort');
  await page.waitForTimeout(3000);
  expect(await card.innerText()).toMatch(/un port de l'ordinateur qui est déjà pris/);
  await page.screenshot({ path: '.e2e/shots/login-refused.png' });
});

test('Providers: when no page opens, the link can be copied and the sign-in stopped', async ({ app, browser, screen }) => {
  const { page, card } = await openProviders(app, browser, screen, 'noBrowser');
  await card.locator('button', { hasText: "Rien ne s'ouvre ? Copier le lien" }).click();
  expect(await page.evaluate('window.__copied')).toEqual([LINK]);
  await page.waitForTimeout(3000);
  await page.screenshot({ path: '.e2e/shots/login-link.png' });
  await page.setViewportSize({ width: 1024, height: 720 });
  await page.waitForTimeout(500);
  await page.screenshot({ path: '.e2e/shots/login-link-narrow.png' });
  await card.locator('button', { hasText: 'Annuler' }).click();
  await card.locator('button', { hasText: 'Connecter' }).waitFor();
});
