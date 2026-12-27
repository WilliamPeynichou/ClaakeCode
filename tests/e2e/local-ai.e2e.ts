import { test, surfaceOf } from '@e2e-dev/web';
import { expect } from 'e2e';
import { engine } from './engine';
import { installTauriMock, type SeedLocalAi } from './tauriMock';
import { openTaff } from './taff/taffMock';

const MODELS = [
  { name: 'ministral-3:8b', gb: 6 },
  { name: 'llama3.2:latest', gb: 2, context: 65_536 },
  { name: 'llama2:latest', gb: 3.8, tools: false },
];
const OLLAMA: SeedLocalAi = { ollama: { state: 'running', models: MODELS } };
const ADVISED = { name: 'unsloth/Qwen3.5-4B-GGUF:Q4_K_M', label: 'Qwen 3.5 4B', downloadBytes: 2.9e9, memoryBytes: 5e9, uses: ['questions', 'documents'] };

const calls = (page: any, cmd: string) =>
  page.evaluate(`JSON.parse(JSON.stringify(window.__mock.calls.filter((c) => c.cmd === '${cmd}').map((c) => c.args)))`);

const shots = async (page: any, name: string) => {
  for (const theme of ['light', 'dark']) {
    await page.evaluate(`document.documentElement.setAttribute('data-theme', '${theme}')`);
    await page.waitForTimeout(200);
    await page.screenshot({ path: `.e2e/shots/local-ai-${name}-${theme}.png` });
  }
  await page.evaluate("document.documentElement.setAttribute('data-theme', 'light')");
};

async function openLocalAi(app: any, browser: any, screen: any, localAi: SeedLocalAi) {
  await app.open('/');
  const page = surfaceOf(engine)!.page();
  await page.addInitScript({
    content: `var __name = (f) => f; (${installTauriMock.toString()})(${JSON.stringify({ localAi })});`,
  });
  await page.reload();
  await expect(screen.getByText('Classic chat')).toBeVisible();
  await browser.locator('[title="Réglages"]').first().tap();
  await screen.getByRole('button', 'IA locale').first().tap();
  await expect(screen.getByText('Cet ordinateur')).toBeVisible();
  return page;
}

test('Local AI: with nothing to install, an advised model is downloaded and used', async ({ app, browser, screen }) => {
  const tooBig = { ...ADVISED, name: 'unsloth/Big-70B-GGUF:Q4_K_M', label: 'Big 70B', memoryBytes: 60 * 2 ** 30 };
  const heavy = { ...ADVISED, name: 'unsloth/Qwen3.5-9B-GGUF:Q4_K_M', label: 'Qwen 3.5 9B', downloadBytes: 5.7e9, memoryBytes: 8e9 };
  const page = await openLocalAi(app, browser, screen, { suggestions: [ADVISED, heavy, tooBig] });
  await expect(screen.getByText('16 Go de mémoire', { exact: false })).toBeVisible();
  await expect(screen.getByText('environ 11 Go ici', { exact: false })).toBeVisible();
  await expect(screen.getByText('Trop grand pour cet ordinateur')).toBeVisible();
  // Without a graphics card, a model can fit and still be of no use.
  expect(await page.locator('.local-ai__model', { hasText: 'très lent ici' }).innerText()).toMatch(/^Qwen 3.5 9B/);
  await expect(screen.getByText('Claake se sert aussi de ses modèles', { exact: false })).toBeVisible();
  await shots(page, 'advised');
  await screen.getByRole('button', 'Télécharger').first().tap();
  await expect(screen.getByText('50 % · 3,3 sur 6,6 Go')).toBeVisible();
  await expect(screen.getByText('Préparation…')).toBeVisible();
  await expect(screen.getByText('Retirer de Claake')).toBeVisible();
  expect(await calls(page, 'local_ai_add')).toEqual([{ engine: 'local', name: ADVISED.name }]);
  await shots(page, 'local');
});

test('Local AI: a stopped download goes on, or leaves nothing behind', async ({ app, browser, screen }) => {
  const page = await openLocalAi(app, browser, screen, { suggestions: [{ ...ADVISED, name: 'unsloth/slow-GGUF:Q4_K_M' }] });
  await screen.getByRole('button', 'Télécharger').tap();
  await screen.getByRole('button', 'Arrêter').tap();
  await expect(screen.getByText('Téléchargement interrompu')).toBeVisible();
  await screen.getByRole('button', 'Reprendre').tap();
  await screen.getByRole('button', 'Arrêter').tap();
  await page.locator('.local-ai__trash').click();
  await expect(screen.getByText('Téléchargement interrompu')).not.toBeVisible();
  expect(await calls(page, 'local_ai_delete')).toEqual([{ engine: 'local', name: 'unsloth/slow-GGUF:Q4_K_M' }]);
});

test('Local AI: a stopped Ollama is opened from here', async ({ app, browser, screen }) => {
  const page = await openLocalAi(app, browser, screen, { ollama: { state: 'stopped', models: MODELS } });
  // The models already chosen stay in sight, but nothing can be changed.
  expect(await page.locator('.local-ai__model button:enabled').count()).toBe(0);
  await screen.getByRole('button', 'Ouvrir Ollama').tap();
  await expect(screen.getByText('0.40.25 en marche')).toBeVisible();
});

test('Local AI: an installed model joins the choice of the chat, and says how fast it is', async ({ app, browser, screen }) => {
  const page = await openLocalAi(app, browser, screen, {
    local: { state: 'running', models: [{ name: ADVISED.name, label: 'Qwen3.5-4B', gb: 2 }, { name: 'maker/New-9B-GGUF:Q4_K_M', label: 'New-9B', gb: 0, tools: false }] },
    ollama: { state: 'running', models: MODELS },
    suggestions: [ADVISED],
  });
  await expect(screen.getByText('Ne sait pas se servir des outils', { exact: false })).toBeVisible();
  await expect(screen.getByText('Modèles conseillés')).not.toBeVisible();
  // Its size is not known.
  expect(await page.locator('.local-ai__model', { hasText: 'New-9B' }).innerText()).toMatch(/^New-9B\n8\.9B\n+Le moteur de Claake n'arrive pas à le lire/);
  const row = page.locator('.local-ai__model', { hasText: 'Qwen3.5-4B' });
  await row.getByText('Utiliser dans Claake').click();
  await row.getByText('Longueur de conversation').waitFor();
  expect(await row.locator('select').inputValue()).toBe('32768');
  // The engine of Claake would take the memory of the other applications.
  expect(await row.locator('option:disabled').count()).toBe(1);
  await shots(page, 'used');

  await row.getByText('Tester', { exact: true }).click();
  await row.getByText('Environ 8 min d\'attente').waitFor();
  expect(await row.locator('[data-pace="slow"]').innerText()).toMatch(/Question simple[^]*2 min/);
  expect(await row.locator('[data-pace="tooSlow"]').count()).toBe(1);
  // The conversation is too short for the RLM chat: no speed is promised for it.
  await row.getByText('au moins 128 000 tokens', { exact: false }).waitFor();
  await shots(page, 'tested');
  await row.locator('select').selectOption('65536');
  await row.getByText('Tester', { exact: true }).waitFor();
  const model = { engine: 'local', name: ADVISED.name };
  expect(await calls(page, 'local_ai_use')).toEqual([model, { ...model, context: 65_536 }]);

  await browser.locator('[title="Réglages"]').first().tap();
  await page.locator('.composer__picker[data-kind="model"] button').first().click();
  const names = await page.locator('.composer__popover--models .composer__popover-row').allInnerTexts();
  expect(names.slice(-2).map((name: string) => name.trim())).toEqual(['Qwen3.5-4B', 'llama3.2']);
  // Thinking would make it much slower: it is a choice.
  await page.locator('.composer__popover--models .composer__popover-row', { hasText: 'Qwen3.5-4B' }).click();
  await page.locator('.composer__picker[data-kind="thinking"]', { hasText: 'Désactivée' }).waitFor({ timeout: 10_000 });
});

test('Local AI: a model of Ollama is downloaded by its name, and the download can be stopped', async ({ app, browser, screen }) => {
  const page = await openLocalAi(app, browser, screen, OLLAMA);
  const field = page.locator('.local-ai__block').last().locator('.local-ai__add input');
  const add = async (name: string) => {
    await field.fill(name);
    await field.press('Enter');
  };
  await add('nope');
  await expect(screen.getByText('le nom est à vérifier', { exact: false })).toBeVisible();
  await add('slow:9b');
  await expect(screen.getByText('50 % · 3,3 sur 6,6 Go')).toBeVisible();
  await expect(screen.getByText('le nom est à vérifier', { exact: false })).not.toBeVisible();
  // The rest of the screen stays usable meanwhile.
  expect(await page.locator('.local-ai__model button:enabled').count()).toBeGreaterThan(2);
  await shots(page, 'download');
  await screen.getByRole('button', 'Arrêter').tap();
  await field.waitFor();
  expect(await calls(page, 'local_ai_stop_download')).toEqual([{}]);
});

test('Local AI: a model is only deleted after a confirmation', async ({ app, browser, screen }) => {
  const page = await openLocalAi(app, browser, screen, OLLAMA);
  await page.locator('[aria-label="Supprimer llama2 de l\'ordinateur"]').first().click();
  await expect(screen.getByText('libérer 3,8 Go', { exact: false })).toBeVisible();
  expect(await calls(page, 'local_ai_delete')).toEqual([]);
  await page.locator('.local-ai__model [data-tone="danger"]').click();
  await page.waitForFunction(() => document.querySelectorAll('.local-ai__model').length === 2);
});

test('Local AI in Taff: the same screen in plain words', async ({ app }) => {
  const page = await openTaff(app, { localAi: { local: { state: 'running', models: MODELS }, suggestions: [ADVISED], speed: [900, 40] } });
  await page.locator('.taff-side__page', { hasText: 'Réglages' }).click();
  await page.locator('.settings-pane__nav-item', { hasText: 'IA locale' }).click();
  const row = page.locator('.local-ai__model', { hasText: 'llama3.2' });
  await row.getByText('Tester', { exact: true }).click();
  await row.getByText('Environ 8 s d\'attente').waitFor();
  await row.getByText('Rapide').waitFor();
  expect(await page.locator('.local-ai').innerText()).not.toMatch(/token|RLM|Ask|8.9B|Ollama|Hugging/);
  await shots(page, 'taff');
});

test('Local AI in Taff: a stopped Ollama is opened from the message that failed', async ({ app, screen }) => {
  const page = await openTaff(app, { localAi: { ollama: { state: 'stopped', models: MODELS } } });
  await page.locator('.composer__picker[data-kind="model"] button').first().click();
  await page.locator('.composer__popover--models .composer__popover-row', { hasText: 'llama3.2' }).click();
  const fail = async (message: string) => {
    await page.locator('.chat-col textarea').fill('Résume le compte rendu');
    await page.locator('.chat-col textarea').press('Enter');
    await page.waitForFunction("window.__taff.calls.some((c) => c.cmd === 'send_message')");
    await page.evaluate(`(() => {
      const { input } = window.__taff.calls.findLast((c) => c.cmd === 'send_message').args;
      window.__taff.emit('agent-event', { workspaceId: input.workspacePath, conversationId: input.conversationId, event: { type: 'error', message: ${JSON.stringify(message)} } });
    })()`);
  };
  await fail('provider error: Ollama is not running');
  const sent = "window.__taff.calls.findLast((c) => c.cmd === 'send_message').args.input.model";
  expect(await page.evaluate(sent)).toMatchObject({ provider: 'ollama', name: 'llama3.2:latest' });
  expect(await page.locator('.composer__picker[data-kind="model"]').first().innerText()).toBe('llama3.2');
  await expect(screen.getByText('Ollama, qui fait tourner ce modèle sur ton ordinateur, est arrêté.')).toBeVisible();
  await shots(page, 'trouble');
  await screen.getByRole('button', 'Ouvrir Ollama').tap();
  await expect(screen.getByText('le message peut être renvoyé', { exact: false })).toBeVisible();

  await fail('provider error: not enough memory for this model');
  await expect(screen.getByText('trop gros pour la mémoire', { exact: false })).toBeVisible();
  await page.locator('.taff-trouble button').click();
  await expect(screen.getByText('Cet ordinateur')).toBeVisible();
});

test('Local AI: a long wait for the first answer is explained', async ({ app }) => {
  const page = await openTaff(app, { localAi: { ollama: { state: 'running', models: MODELS } } });
  await page.locator('.composer__picker[data-kind="model"] button').first().click();
  await page.locator('.composer__popover--models .composer__popover-row', { hasText: 'llama3.2' }).click();
  await page.locator('.chat-col textarea').fill('Résume le compte rendu');
  await page.locator('.chat-col textarea').press('Enter');
  const why = page.getByText('La première réponse peut demander quelques minutes', { exact: false });
  await why.waitFor({ state: 'attached' });
  expect(await why.isVisible()).toBe(false);
  await page.evaluate("document.getAnimations().find((one) => one.animationName === 'long-wait').finish()");
  expect(await why.isVisible()).toBe(true);
  await shots(page, 'wait');
});

test('Local AI: in the smallest window, the end of the screen is reached by scrolling', async ({ app, browser, screen }) => {
  const page = await openLocalAi(app, browser, screen, OLLAMA);
  await page.setViewportSize({ width: 1100, height: 720 });
  await page.mouse.move(580, 400);
  await page.mouse.wheel(0, 3000);
  await page.waitForTimeout(400);
  const { y, height } = await page.locator('.local-ai__add a').last().boundingBox();
  expect(y + height).toBeLessThan(720);
  await shots(page, 'small');
});
