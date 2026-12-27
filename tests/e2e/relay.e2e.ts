import { test, surfaceOf } from '@e2e-dev/web';
import { expect } from 'e2e';
import { engine } from './engine';
import { installTauriMock, type MockOptions } from './tauriMock';

const SMALL = { local: { state: 'running' as const, models: [{ name: 'unsloth/Qwen3.5-4B-GGUF:Q4_K_M', label: 'Qwen 3.5 4B', gb: 2.7, context: 32_768 }] } };

const calls = (page: any, cmd: string) =>
  page.evaluate(`JSON.parse(JSON.stringify(window.__mock.calls.filter((c) => c.cmd === '${cmd}').map((c) => c.args)))`);

const shots = async (page: any, name: string) => {
  for (const theme of ['light', 'dark']) {
    await page.evaluate(`document.documentElement.setAttribute('data-theme', '${theme}')`);
    await page.waitForTimeout(200);
    await page.screenshot({ path: `.e2e/shots/relay-${name}-${theme}.png` });
  }
  await page.evaluate("document.documentElement.setAttribute('data-theme', 'light')");
};

async function open(app: any, screen: any, options: MockOptions) {
  await app.open('/');
  const page = surfaceOf(engine)!.page();
  await page.addInitScript({ content: `var __name = (f) => f; (${installTauriMock.toString()})(${JSON.stringify(options)});` });
  await page.reload();
  await expect(screen.getByText('Classic chat')).toBeVisible();
  return page;
}

async function openSettings(browser: any, screen: any) {
  await browser.locator('[title="Réglages"]').first().tap();
  await screen.getByRole('button', 'Orchestrateur').first().tap();
}

test('Model routing: without a local model, it says what is missing', async ({ app, browser, screen }) => {
  await open(app, screen, {});
  await openSettings(browser, screen);
  await screen.getByRole('button', 'Ouvrir IA locale').tap();
  await expect(screen.getByText('Cet ordinateur')).toBeVisible();
});

test('Model routing: the rules and the instructions are kept', async ({ app, browser, screen }) => {
  const page = await open(app, screen, { localAi: SMALL });
  await openSettings(browser, screen);
  await expect(screen.getByText('Environ 95 tokens à lire', { exact: false })).toBeVisible();
  await shots(page, 'rules');
  expect(await calls(page, 'save_relay_settings')).toEqual([]);

  await page.getByLabel('Donner les demandes simples', { exact: false }).check();
  const words = page.getByLabel('Mots de la demande', { exact: false }).first();
  await words.fill('tradui, en anglais,');
  await words.blur();
  await page.getByLabel('Supprimer la règle Résumer un texte collé').click();
  await page.getByLabel('Consignes').fill('Réponds en un mot.');
  await page.getByLabel('Consignes').blur();
  const { settings } = (await calls(page, 'save_relay_settings')).at(-1);
  expect(settings.on).toBe(true);
  expect(settings.rules.map((rule: any) => rule.name)).toEqual(['Traduire', 'Reformuler ou corriger', 'Demander une définition']);
  expect(settings.rules[0]).toEqual({ name: 'Traduire', on: true, words: ['tradui', 'en anglais'], maxWords: 300, model: { provider: 'local', name: 'unsloth/Qwen3.5-4B-GGUF:Q4_K_M' } });
  expect(settings.instructions).toBe('Réponds en un mot.');
});

test('Model routing: a trial compares two answers, and its verdict is counted', async ({ app, browser, screen }) => {
  const page = await open(app, screen, { localAi: SMALL });
  await openSettings(browser, screen);
  await screen.getByRole('button', 'Traduis « à bientôt » en espagnol').tap();
  await page.getByLabel('Comparer avec').selectOption({ label: 'Sonnet 5' });
  await screen.getByRole('button', 'Essayer').tap();
  await expect(screen.getByText('le modèle local répondrait : règle « Traduire »', { exact: false })).toBeVisible();
  await expect(screen.getByText('La réponse locale suffit ?')).toBeVisible();
  expect(await page.locator('.relay__answers strong').allInnerTexts()).toEqual(['Qwen 3.5 4B', 'Sonnet 5']);
  expect(await page.locator('.relay__text').allInnerTexts()).toEqual(['Hasta pronto', 'Hasta pronto']);
  await screen.getByRole('button', 'Oui').tap();
  await expect(screen.getByText('1 sur 1')).toBeVisible();
  await page.locator('.relay__answers').scrollIntoViewIfNeeded();
  await shots(page, 'trial');

  // The small model leaves the request: nothing to judge.
  await page.getByLabel('Essayer une demande').fill('Quelle est la météo à Nantes ?');
  await screen.getByRole('button', 'Essayer').tap();
  await expect(screen.getByText('aucune règle ne correspond', { exact: false })).toBeVisible();
  await expect(screen.getByText('Laisse la demande au modèle du chat.').first()).toBeVisible();
  await expect(screen.getByText('La réponse locale suffit ?')).not.toBeVisible();
  const judged = await calls(page, 'relay_judge');
  expect(judged.map(({ result }: any) => [result.prompt, result.rule, result.model, result.state, result.enough])).toEqual([
    ['Traduis « à bientôt » en espagnol', 'Traduire', 'Qwen 3.5 4B', 'answered', true],
    ['Quelle est la météo à Nantes ?', '', 'Qwen 3.5 4B', 'passed', null],
  ]);
});

test('Chat: a local answer is marked, and asked again to the model of the chat', async ({ app, screen }) => {
  const page = await open(app, screen, { localAi: SMALL, relayed: true });
  await expect(screen.getByText('Qwen 3.5 4B, sur cet ordinateur')).toBeVisible();
  await shots(page, 'chat');
  await screen.getByRole('button', 'Refaire avec Sonnet 5').tap();
  await expect(screen.getByText('Hasta pronto')).not.toBeVisible();
  const [{ input }] = await calls(page, 'send_message');
  expect([input.text, input.rewriteFromHistoryIndex, input.relay, input.model.name]).toEqual(['Traduis « à bientôt » en espagnol', 0, false, 'claude-sonnet-5']);
});

test('Chat: what the small model wrote before leaving the request goes away', async ({ app, screen }) => {
  const page = await open(app, screen, { localAi: SMALL });
  const event = (event: object) => page.evaluate((event: any) => (window as any).__mock.agentEvent('c-classic', event), event);
  const relay = { type: 'relay', model: 'Qwen 3.5 4B', rule: 'Traduire' };
  await event({ type: 'turn_started' });
  await event({ ...relay, state: 'trying', duration_ms: 0 });
  await expect(screen.getByText('Qwen 3.5 4B répond, sur cet ordinateur')).toBeVisible();
  await event({ type: 'text_started' });
  await event({ type: 'text_chunk', delta: 'Je ne vois pas ce fichier.' });
  await expect(screen.getByText('Je ne vois pas ce fichier.')).toBeVisible();
  await event({ ...relay, state: 'passed', duration_ms: 3_000 });
  await expect(screen.getByText('Je ne vois pas ce fichier.')).not.toBeVisible();
  await event({ type: 'text_started' });
  await event({ type: 'text_chunk', delta: 'Voici le fichier traduit.' });
  await event({ type: 'text_finished' });
  await event({ type: 'turn_finished' });
  await expect(screen.getByText('Voici le fichier traduit.')).toBeVisible();
  await expect(screen.getByText('Qwen 3.5 4B a laissé la demande au modèle du chat, après 3 s')).toBeVisible();
});
