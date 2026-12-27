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

async function openDiagram(browser: any, screen: any) {
  await openSettings(browser, screen);
  await screen.getByRole('button', 'Ouvrir le schéma').tap();
  await expect(screen.getByRole('button', 'Schéma de départ')).toBeVisible();
}

const box = (page: any, id: string) => page.locator(`[data-box="${id}"]`);

/** Moves the mouse as a hand does, from the middle of an element. */
async function drag(page: any, from: any, to: { x: number; y: number }) {
  const start = await from.boundingBox();
  await page.mouse.move(start.x + start.width / 2, start.y + start.height / 2);
  await page.mouse.down();
  await page.mouse.move(to.x - 20, to.y - 10, { steps: 4 });
  await page.mouse.move(to.x, to.y, { steps: 2 });
  await page.mouse.up();
}

const middle = async (element: any) => {
  const { x, y, width, height } = await element.boundingBox();
  return { x: x + width / 2, y: y + height / 2 };
};

const flowOf = async (page: any) => (await calls(page, 'save_relay_flow')).at(-1).flow;
const wires = async (page: any) => (await flowOf(page)).wires.map((wire: any) => [wire.from, wire.case, wire.to].join(' ')).sort();

test('Model routing: nothing is saved before the first change', async ({ app, browser, screen }) => {
  const page = await open(app, screen, { localAi: SMALL });
  await openSettings(browser, screen);
  await expect(screen.getByText('Les essais jugés', { exact: false })).toBeVisible();
  await shots(page, 'settings');
  expect(await calls(page, 'save_relay_flow')).toEqual([]);
  await page.getByLabel('Suivre ce chemin dans le chat', { exact: false }).check();
  expect((await flowOf(page)).on).toBe(true);
});

test('Model routing: the boxes are moved and wired with the mouse', async ({ app, browser, screen }) => {
  const page = await open(app, screen, { localAi: SMALL });
  await openDiagram(browser, screen);
  await page.waitForTimeout(300);
  await shots(page, 'diagram');

  // A box moves, and stays on the grid.
  const place = await middle(box(page, 'chat').locator('.relay-box__head'));
  await drag(page, box(page, 'chat').locator('.relay-box__head'), { x: place.x - 30, y: place.y + 120 });
  const moved = (await flowOf(page)).boxes.find((one: any) => one.id === 'chat');
  expect([moved.x < 820, moved.y > 60, moved.x % 10, moved.y % 10]).toEqual([true, true, 0, 0]);

  // From a way out to a box: its old wire goes away.
  await page.waitForTimeout(300);
  await drag(page, box(page, 'task').locator('[data-way="summarize"] i'), await middle(box(page, 'chat')));
  expect(await wires(page)).toEqual(['request  task', 'small  chat', 'task  chat', 'task summarize chat', 'task translate small']);

  // To an empty place: a new box, already wired.
  const sort = await box(page, 'task').boundingBox();
  await drag(page, box(page, 'task').locator('[data-way="summarize"] i'), { x: sort.x + sort.width + 60, y: sort.y + sort.height + 120 });
  await shots(page, 'drop');
  await page.getByRole('menuitem', { name: 'Ajouter un modèle' }).click();
  const added = (await flowOf(page)).boxes.at(-1);
  expect([added.kind, added.instructions]).toEqual(['model', 'Réponds court.']);
  expect(await wires(page)).toContain(`task summarize ${added.id}`);
  await page.locator('.relay-panel').waitFor();

  // Undo, twice: the box, then its wire to the chat.
  await page.keyboard.press('Escape');
  await page.locator('.relay-dialog').waitFor({ state: 'detached' });
  await screen.getByRole('button', 'Ouvrir le schéma').tap();
  await screen.getByRole('button', 'Annuler').tap();
  await screen.getByRole('button', 'Annuler').tap();
  expect(await wires(page)).toContain('task summarize small');

  // The view: the wheel moves it, a pinch zooms, and a box that is selected comes back into sight.
  const plane = () => page.locator('.relay-board__plane').getAttribute('style');
  const before = await plane();
  const board = await middle(page.locator('.relay-board'));
  await page.mouse.move(board.x, board.y);
  await page.mouse.wheel(-3_000, 0);
  await page.locator('.relay-board').evaluate((room: any) => room.dispatchEvent(Object.assign(new Event('gesturechange', { cancelable: true }), { scale: 1.2, clientX: 400, clientY: 300 })));
  expect(await plane()).not.toEqual(before);
  expect(await plane()).toContain('scale(1.2');
  await box(page, 'chat').press('Enter');
  const [seen, panel] = [await box(page, 'chat').boundingBox(), await page.locator('.relay-panel').boundingBox()];
  expect(seen.x + seen.width <= panel.x).toBe(true);
  await screen.getByRole('button', 'Tout voir').tap();
  await page.waitForTimeout(300);

  // A wire is cut in its middle.
  await page.getByRole('button', { name: 'Couper le fil de « Traduire » vers « Petit modèle »' }).click({ force: true });
  expect(await wires(page)).not.toContain('task translate small');
});

test('Model routing: a sort, a model and their wires are set without the mouse', async ({ app, browser, screen }) => {
  const page = await open(app, screen, { localAi: SMALL });
  await openDiagram(browser, screen);
  await box(page, 'task').press('Enter');
  const words = page.getByLabel('Mots du cas « Traduire »');
  await words.fill('tradui, en anglais,');
  await words.blur();
  await page.getByLabel('Monter le cas « Résumer »').click();
  await page.getByLabel('Supprimer le cas « Résumer »').click();
  await page.getByLabel('Fil de « Tout le reste »', { exact: true }).selectOption({ label: 'Petit modèle' });
  await shots(page, 'sort');
  let flow = await flowOf(page);
  expect(flow.boxes[1].cases).toEqual([{ id: 'translate', name: 'Traduire', test: 'words', words: ['tradui', 'en anglais'], maxWords: 300 }]);
  expect(await wires(page)).toEqual(['request  task', 'small  chat', 'task  small', 'task translate small']);

  await box(page, 'small').press('Enter');
  await expect(screen.getByText('Environ 95 tokens à lire', { exact: false })).toBeVisible();
  await page.getByLabel('Consignes').fill('Réponds en un mot.');
  await page.getByLabel('Consignes').blur();
  await page.getByLabel('Attente du premier mot').selectOption('60');
  await shots(page, 'model');
  flow = await flowOf(page);
  expect(flow.boxes[2]).toMatchObject({ instructions: 'Réponds en un mot.', patienceSeconds: 60, model: { provider: 'local', name: 'unsloth/Qwen3.5-4B-GGUF:Q4_K_M' } });

  // The request and the model of the chat stay; a box without a wire says it.
  await box(page, 'chat').press('Delete');
  await box(page, 'task').press('Delete');
  flow = await flowOf(page);
  expect(flow.boxes.map((one: any) => one.id)).toEqual(['request', 'small', 'chat']);
  await page.getByLabel("Aucune demande n'arrive ici", { exact: false }).waitFor();
});

test('Model routing: a trial shows its way, and its verdict is counted', async ({ app, browser, screen }) => {
  const page = await open(app, screen, { localAi: SMALL });
  await openDiagram(browser, screen);
  await screen.getByRole('button', 'Traduis « à bientôt » en espagnol').tap();
  await screen.getByRole('button', 'Essayer').tap();
  await expect(screen.getByText('Traduire : mot « tradui »')).toBeVisible();
  await expect(screen.getByText('Cette réponse suffit ?')).toBeVisible();
  expect(await page.locator('.relay-steps__text').allInnerTexts()).toEqual(['Hasta pronto']);
  expect(await page.locator('.relay-wire[data-taken]').count()).toBe(2);
  await box(page, 'small').getByText('A répondu en 2,1 s').waitFor();
  await page.getByLabel('Comparer avec').selectOption({ label: 'Sonnet 5' });
  await expect(screen.getByText('Hasta luego')).toBeVisible();
  await screen.getByRole('button', 'Oui').tap();
  await shots(page, 'trial');

  // For the model of the chat: a trial does not call it.
  await page.getByRole('textbox', { name: 'Essayer une demande' }).fill('Quelle est la météo à Nantes ?');
  await page.keyboard.press('Enter');
  await expect(screen.getByText('Dans le chat, il répondrait ici', { exact: false })).toBeVisible();
  await expect(screen.getByText('Cette réponse suffit ?')).not.toBeVisible();
  // The same request, to one box only.
  await box(page, 'small').press('Enter');
  await screen.getByRole('button', 'Essayer cette boîte seule').tap();
  await expect(screen.getByText('Cette réponse suffit ?')).toBeVisible();
  expect((await calls(page, 'relay_try')).map(({ start, prompt }: any) => [start, prompt])).toEqual([
    [null, 'Traduis « à bientôt » en espagnol'], [null, 'Quelle est la météo à Nantes ?'], ['small', 'Quelle est la météo à Nantes ?'],
  ]);
  expect((await calls(page, 'relay_judge')).map(({ result }: any) => result)).toEqual([
    { prompt: 'Traduis « à bientôt » en espagnol', rule: 'Traduire', model: 'Qwen 3.5 4B', state: 'answered', durationMs: 2_100, enough: true },
  ]);
  await page.getByLabel('Fermer', { exact: true }).click();
  await expect(screen.getByText('1 sur 1')).toBeVisible();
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
  await expect(screen.getByText('Qwen 3.5 4B a laissé la demande, après 3 s')).toBeVisible();
});
