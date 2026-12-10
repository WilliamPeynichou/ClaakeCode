import { test, surfaceOf } from '@e2e-dev/web';
import { expect } from 'e2e';
import { engine } from './engine';
import { installTauriMock, type MockOptions } from './tauriMock';

async function openApp(app: { open: (path: string) => Promise<unknown> }, options: MockOptions) {
  await app.open('/');
  const page = surfaceOf(engine)!.page();
  await page.addInitScript({
    content: `var __name = (f) => f; (${installTauriMock.toString()})(${JSON.stringify(options)});`,
  });
  await page.reload();
  return page;
}

const titlebarTickets = (page: any) => page.locator('.titlebar__btn', { hasText: 'Tickets' });
const calls = (page: any, cmd: string) =>
  page.evaluate((name: string) => JSON.parse(JSON.stringify((window as any).__mock.calls.filter((c: any) => c.cmd === name).map((c: any) => c.args))), cmd);

test('Tickets board: no entry for a normal account', async ({ app }) => {
  const page = await openApp(app, { account: { login: 'octocat' }, seedTickets: true });
  await page.locator('[title="Réglages"]').first().click();
  await page.locator('nav[aria-label="Sections des réglages"] button', { hasText: /^\s*Compte\s*$/ }).click();
  await page.getByText('Connecté en tant que octocat').waitFor();
  expect(await titlebarTickets(page).count()).toBe(0);
  expect(await page.locator('nav[aria-label="Sections des réglages"] button', { hasText: /^\s*Tickets\s*$/ }).count()).toBe(0);
});

test('Tickets board: columns, search, move, git panel and merge for the super admin', async ({ app }) => {
  const page = await openApp(app, { account: { login: 'admin-user', admin: true }, seedTickets: true, seedRlm: true });
  await titlebarTickets(page).waitFor();
  await titlebarTickets(page).click();
  const board = page.getByTestId('tickets-board');
  await board.waitFor();
  await page.getByTestId('admin-ticket').first().waitFor();
  const counts = await board.getByTestId('column-count').allTextContents();
  expect(counts).toEqual(['1', '0', '0', '1', '0']);

  await board.getByLabel('Rechercher').fill('introuvable');
  await page.waitForFunction(() => document.querySelectorAll('[data-testid="admin-ticket"]').length === 0);
  await board.getByLabel('Rechercher').fill('');

  await board.locator('.tickets-board__card', { hasText: 'Le bouton Envoyer' }).getByLabel('Déplacer vers').selectOption('seen');
  await page.waitForFunction(() => document.querySelectorAll('[data-status="seen"] [data-testid="admin-ticket"]').length === 1);
  expect(await calls(page, 'admin_ticket_update')).toEqual([{ input: { id: 't-old', status: 'seen' } }]);

  await page.evaluate(() => { (window as any).__mock.tickets.find((t: any) => t.id === 't-old').fixBranch = 'claakecode/rlm-old'; });
  await page.getByRole('button', { name: 'Actualiser' }).first().click();
  await page.getByTestId('admin-ticket').filter({ hasText: 'Le bouton Envoyer' }).click();
  const git = page.getByTestId('ticket-git');
  await git.getByText('1 commit en avance sur main').waitFor();
  await git.getByText('fix: send button (ticket t-old)').waitFor();

  await git.getByRole('button', { name: 'Voir le diff' }).click();
  await page.getByTestId('ticket-diff').waitFor();
  expect(await page.getByTestId('ticket-diff').textContent()).toContain('+fixed');

  await page.evaluate(() => { (window as any).confirm = (message: string) => ((window as any).__confirmed = message, true); });
  await git.getByRole('button', { name: 'Fusionner dans main' }).click();
  await git.getByText('Déjà dans main').waitFor();
  expect(await page.evaluate(() => (window as any).__confirmed)).toContain('Fusionner claakecode/rlm-old dans main ?');
  expect(await calls(page, 'ticket_branch_merge')).toEqual([{ input: { workspacePath: '/tmp/e2e-workspace', branch: 'claakecode/rlm-old' } }]);

  await git.getByRole('button', { name: 'Marquer résolu' }).click();
  await page.waitForFunction(() => (window as any).__mock.tickets.find((t: any) => t.id === 't-old').status === 'resolved');
});

test('Tickets board: "Agent tickets" queues /triage-tickets in a new RLM chat', async ({ app }) => {
  const page = await openApp(app, { account: { login: 'admin-user', admin: true }, seedTickets: true });
  await titlebarTickets(page).click();
  await page.getByRole('button', { name: 'Agent tickets' }).click();
  await page.waitForFunction(() => (document.querySelector('textarea') as HTMLTextAreaElement | null)?.value === '/triage-tickets /tmp/.claakecode/tickets/triage-1.md');
});
