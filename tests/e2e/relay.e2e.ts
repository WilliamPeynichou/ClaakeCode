import { test, surfaceOf } from '@e2e-dev/web';
import { expect } from 'e2e';
import { engine } from './engine';
import { playRustScreen } from './rustScreen';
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
  await playRustScreen(page);
  await page.addInitScript({ content: `var __name = (f) => f; (${installTauriMock.toString()})(${JSON.stringify(options)});` });
  await page.reload();
  await expect(screen.getByText('Classic chat')).toBeVisible();
  return page;
}

async function openSettings(browser: any, screen: any) {
  await browser.locator('[title="Réglages"]').first().tap();
  await screen.getByRole('button', 'Orchestrateur').first().tap();
}

async function openDiagram(browser: any, screen: any) {
  await openSettings(browser, screen);
  await screen.getByRole('button', 'Ouvrir le schéma').tap();
  await expect(screen.getByRole('button', 'Schéma de départ')).toBeVisible();
}

const box = (page: any, id: string) => page.locator(`#relay-box-${id}`);
const way = (page: any, id: string) => page.locator(`#relay-way-${id} i`);
const wire = (page: any, from: string, to: string) => page.getByRole('button', { name: `Couper le fil de « ${from} » vers « ${to} »` });

const middle = async (element: any) => {
  const { x, y, width, height } = await element.boundingBox();
  return { x: x + width / 2, y: y + height / 2 };
};

/** Moves the mouse as a hand does, from the middle of an element. */
async function drag(page: any, from: any, to: { x: number; y: number }) {
  const start = await middle(from);
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move(to.x - 20, to.y - 10, { steps: 4 });
  await page.mouse.move(to.x, to.y, { steps: 2 });
  await page.mouse.up();
}

test('Model routing: without a local model, it says what is missing', async ({ app, browser, screen }) => {
  const page = await open(app, screen, {});
  // From the chat too.
  await page.locator('.composer__picker[data-kind="mode"] button').first().click();
  await page.getByRole('button', { name: 'Orchestrateur' }).click();
  await screen.getByRole('button', 'Ouvrir IA locale').tap();
  await expect(screen.getByText('Cet ordinateur')).toBeVisible();
  expect(await calls(page, 'set_conversation_mode')).toEqual([]);
});

test('Model routing: the boxes are moved and wired with the mouse', async ({ app, browser, screen }) => {
  const page = await open(app, screen, { localAi: SMALL });
  await openSettings(browser, screen);
  await expect(screen.getByText('Les essais jugés', { exact: false })).toBeVisible();
  await shots(page, 'settings');
  await screen.getByRole('button', 'Ouvrir le schéma').tap();
  await box(page, 'chat').waitFor();
  await page.waitForTimeout(300);
  await shots(page, 'diagram');

  // A box moves with the hand.
  const place = await middle(box(page, 'chat'));
  await drag(page, box(page, 'chat').locator('strong'), { x: place.x - 30, y: place.y + 60 });
  const moved = await middle(box(page, 'chat'));
  expect(moved.y - place.y > 40).toBe(true);

  // From a way out to a box: its old wire goes away.
  await drag(page, way(page, 'task-summarize'), await middle(box(page, 'chat')));
  await wire(page, 'Résumer un texte collé', 'Modèle du chat').waitFor({ state: 'attached' });
  expect(await wire(page, 'Résumer un texte collé', 'Petit modèle').count()).toBe(0);

  // To an empty place: a new box, already wired, whose name is written at once.
  const small = await box(page, 'small').boundingBox();
  await drag(page, way(page, 'task-define'), { x: small.x + 40, y: small.y + small.height + 90 });
  await shots(page, 'drop');
  await page.keyboard.press('Enter');
  const name = page.getByLabel('Nom de la boîte');
  await name.fill('Dictionnaire');
  await name.press('Tab');
  await wire(page, 'Demander une définition', 'Dictionnaire').waitFor({ state: 'attached' });
  expect(await page.locator('.relay-box').count()).toBe(6);

  // Kept when the window is closed. Undo: its name, then the box.
  await page.keyboard.press('Escape');
  await page.locator('.relay-dialog').waitFor({ state: 'detached' });
  await screen.getByRole('button', 'Ouvrir le schéma').tap();
  await expect(screen.getByText('Dictionnaire')).toBeVisible();
  await screen.getByRole('button', 'Annuler').tap();
  await page.keyboard.press('Control+z');
  await wire(page, 'Demander une définition', 'Petit modèle').waitFor({ state: 'attached' });

  // The view: the wheel moves it, a pinch zooms, and a box that is selected comes back into sight.
  const plane = () => page.locator('.relay-board__plane').getAttribute('style');
  const board = await middle(page.locator('.relay-board'));
  await page.mouse.move(board.x, board.y);
  await page.mouse.wheel(-3_000, 0);
  await page.locator('.relay-board').evaluate((room: any) => room.dispatchEvent(Object.assign(new Event('gesturechange', { bubbles: true, cancelable: true }), { scale: 1.2, clientX: 400, clientY: 300 })));
  await page.waitForTimeout(100);
  const zoomed = await plane();
  await box(page, 'chat').press('Enter');
  await page.locator('.relay-panel').waitFor();
  expect(await plane()).not.toEqual(zoomed);
  const [seen, panel] = [await box(page, 'chat').boundingBox(), await page.locator('.relay-panel').boundingBox()];
  expect(seen.x + seen.width <= panel.x).toBe(true);
  await screen.getByRole('button', 'Tout voir').tap();
  await page.waitForTimeout(300);

  // A wire is cut in its middle, with the mouse or the keyboard.
  await wire(page, 'Traduire', 'Petit modèle').click({ force: true });
  await page.locator('#relay-way-task-translate i[data-free]').waitFor();
  await wire(page, 'Reformuler ou corriger', 'Petit modèle').press('Enter');
  await page.locator('#relay-way-task-rephrase i[data-free]').waitFor();
});

test('Model routing: what the user writes stays while the screen is drawn again', async ({ app, browser, screen }) => {
  const page = await open(app, screen, { localAi: SMALL });
  await openDiagram(browser, screen);
  await box(page, 'task').press('Enter');
  const words = page.getByLabel('Mots du cas « Traduire »');
  await words.fill('tradui, en anglais,');
  await words.blur();
  await page.waitForTimeout(100);
  expect(await words.inputValue()).toBe('tradui, en anglais');
  await page.getByLabel('Supprimer le cas « Demander une définition »').click();
  await page.getByLabel('Monter le cas « Résumer un texte collé »').click();
  await page.getByLabel('Fil de « Tout le reste »', { exact: true }).selectOption({ label: 'Petit modèle' });
  await shots(page, 'sort');
  await wire(page, 'Tout le reste', 'Petit modèle').waitFor({ state: 'attached' });
  expect(await page.locator('.relay-panel__cases input[type="text"]').evaluateAll((fields: any[]) => fields.map((field) => field.value))).toEqual(['Traduire', 'Résumer un texte collé', 'Reformuler ou corriger']);

  await box(page, 'small').press('Enter');
  await expect(screen.getByText('tokens à lire avant la demande', { exact: false })).toBeVisible();
  await page.getByLabel('Consignes', { exact: true }).fill('Réponds en un mot.');
  await page.getByLabel('Consignes', { exact: true }).blur();
  await expect(screen.getByText('Environ 4 tokens à lire', { exact: false })).toBeVisible();
  // A box keeps a name.
  await page.getByLabel('Nom de la boîte').fill('');
  await page.getByLabel('Nom de la boîte').blur();
  await page.waitForTimeout(100);
  expect(await page.getByLabel('Nom de la boîte').inputValue()).toBe('Petit modèle');
  await page.getByLabel('Attente du premier mot').selectOption('60');
  await shots(page, 'model');

  // An answer comes while the next request is written: the words and the focus stay.
  const prompt = page.getByRole('textbox', { name: 'Essayer une demande' });
  await prompt.fill('Traduis « oui »');
  await prompt.press('Enter');
  await prompt.pressSequentially(' puis « non »', { delay: 40 });
  await expect(screen.getByText('Cette réponse suffit ?')).toBeVisible();
  await prompt.pressSequentially(' !');
  expect(await prompt.inputValue()).toBe('Traduis « oui » puis « non » !');

  // The request and the model of the chat stay; a box without a wire says it.
  await box(page, 'chat').press('Delete');
  await box(page, 'task').press('Delete');
  await page.getByLabel("Aucune demande n'arrive ici", { exact: false }).waitFor();
  expect(await page.locator('.relay-box strong').allInnerTexts()).toEqual(['Demande', 'Hors de sa portée ?', 'Petit modèle', 'Modèle du chat']);
});

test('Model routing: a trial shows its way, and its verdict is counted', async ({ app, browser, screen }) => {
  const page = await open(app, screen, { localAi: SMALL });
  await openDiagram(browser, screen);
  await screen.getByRole('button', 'Traduis « à bientôt » en espagnol').tap();
  await screen.getByRole('button', 'Essayer').tap();
  await expect(screen.getByText('Traduire : mot « tradui »')).toBeVisible();
  await expect(screen.getByText('Cette réponse suffit ?')).toBeVisible();
  expect(await page.locator('.relay-steps__text').allInnerTexts()).toEqual(['Hasta pronto']);
  expect(await page.locator('.relay-wire[data-taken]').count()).toBe(3);
  await box(page, 'small').getByText('A répondu en', { exact: false }).waitFor();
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
  await expect(screen.getByText('Laisse la demande', { exact: false })).toBeVisible();
  await page.getByLabel('Fermer', { exact: true }).click();
  await expect(screen.getByText('1 sur 1')).toBeVisible();
});

const mode = (page: any) => page.locator('.composer__picker[data-kind="mode"] > button');

async function choose(page: any, name: string) {
  await mode(page).click();
  await page.locator('.composer__picker[data-kind="mode"] [role="menu"]').getByRole('button', { name }).click();
}

test('Chat and RLM: the boxes are chosen like a mode, and each chat keeps its choice', async ({ app, screen }) => {
  const page = await open(app, screen, { localAi: SMALL, seedRlm: true });
  await mode(page).click();
  await shots(page, 'mode');
  await mode(page).click();
  await choose(page, 'Orchestrateur');
  expect(await mode(page).getAttribute('aria-label')).toBe('Orchestrateur');
  await page.locator('.chat-col textarea').first().fill('Traduis « oui »');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(200);
  expect((await calls(page, 'send_message')).map(({ input }: any) => [input.text, input.mode])).toEqual([['Traduis « oui »', 'relay']]);

  await page.locator('.chat-surface-tab[data-surface="rlm"]').click();
  await expect(screen.getByText("réponse persistée d'hier")).toBeVisible();
  expect(await mode(page).getAttribute('aria-label')).toBe('Agir');
  await choose(page, 'Orchestrateur');
  await page.locator('.chat-col textarea').first().fill('Traduis « non »');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(200);
  expect((await calls(page, 'send_rlm_message')).map(({ input }: any) => [input.text, input.mode])).toEqual([['Traduis « non »', 'relay']]);
  await page.locator('.chat-surface-tab[data-surface="chat"]').click();
  await page.waitForTimeout(300);
  expect(await mode(page).getAttribute('aria-label')).toBe('Orchestrateur');
});

test('Chat: a local answer is marked, and asked again to the model of the chat', async ({ app, screen }) => {
  const page = await open(app, screen, { localAi: SMALL, relayed: true });
  await expect(screen.getByText('Qwen 3.5 4B, sur cet ordinateur')).toBeVisible();
  await choose(page, 'Orchestrateur');
  await shots(page, 'chat');
  await screen.getByRole('button', 'Refaire avec Sonnet 5').tap();
  await expect(screen.getByText('Hasta pronto')).not.toBeVisible();
  const [{ input }] = await calls(page, 'send_message');
  expect([input.text, input.rewriteFromHistoryIndex, input.mode, input.model.name]).toEqual(['Traduis « à bientôt » en espagnol', 0, 'act', 'claude-sonnet-5']);
  expect(await mode(page).getAttribute('aria-label')).toBe('Orchestrateur');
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
