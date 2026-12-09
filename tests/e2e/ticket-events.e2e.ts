import { test, surfaceOf } from '@e2e-dev/web';
import { expect } from 'e2e';
import { engine } from './engine';
import { installTauriMock, type MockOptions } from './tauriMock';

// Desktop ticket refresh: `tickets-changed` hints from the Rust event service, and the 60 s fallback.
async function openApp(app: { open: (path: string) => Promise<unknown> }, options: MockOptions, fakeClock = false) {
  await app.open('/');
  const page = surfaceOf(engine)!.page();
  await page.addInitScript({
    content: `var __name = (f) => f; (${installTauriMock.toString()})(${JSON.stringify(options)});`,
  });
  if (fakeClock) await page.clock.install();
  await page.reload();
  // Messaging is opt-in per ticket; enable it before any section loads the tickets.
  await page.evaluate(() => {
    (window as any).__mock.tickets.find((t: any) => t.id === 't-old').messagingEnabled = true;
  });
  return page;
}

const openSection = async (page: any, name: RegExp) => {
  await page.locator('[title="Réglages"]').first().click();
  await page.locator('nav[aria-label="Sections des réglages"] button', { hasText: name }).click();
};

/** Server-side change on t-old: an admin message and a new status. */
const changeOnServer = (page: any, status: string, emitEvent: boolean) =>
  page.evaluate(({ status, emitEvent }: { status: string; emitEvent: boolean }) => {
    const mock = (window as any).__mock;
    const ticket = mock.tickets.find((t: any) => t.id === 't-old');
    ticket.status = status;
    ticket.updatedAtMs = Date.now();
    mock.ticketMessages['t-old'] = [{ id: 'm1', from: 'admin', text: 'Pouvez-vous réessayer ?', createdAtMs: Date.now() }];
    if (emitEvent) mock.emit('tickets-changed', { ticketId: 't-old', updatedAtMs: ticket.updatedAtMs });
  }, { status, emitEvent });

test('Tickets realtime: an event refreshes my list and open thread, the reply draft stays', async ({ app }) => {
  const page = await openApp(app, { account: { login: 'octocat' }, seedTickets: true });
  await openSection(page, /^\s*Signaler un bug\s*$/);
  const mine = page.getByTestId('my-ticket').filter({ hasText: 'Le bouton Envoyer' });
  await mine.locator('.support-ticket').click();
  const thread = page.getByTestId('ticket-thread');
  await thread.getByText('Aucun message', { exact: false }).waitFor();
  await thread.locator('textarea').fill('Brouillon en cours');

  await changeOnServer(page, 'in_progress', true);
  await thread.getByText('Pouvez-vous réessayer ?').waitFor();
  await mine.locator('.settings-pane__chip', { hasText: 'En cours' }).waitFor();
  expect(await thread.locator('textarea').inputValue()).toBe('Brouillon en cours');
});

test('Tickets realtime: without events the admin view refreshes every 60 s and keeps drafts', async ({ app }) => {
  const page = await openApp(app, { account: { login: 'admin-user', admin: true }, seedTickets: true }, true);
  await openSection(page, /^\s*Tickets\s*$/);
  await page.getByTestId('admin-ticket').first().waitFor();
  expect(await page.getByTestId('admin-ticket').count()).toBe(2);

  // A new ticket appears in the list on the next fallback refresh.
  await page.evaluate(() => {
    const mock = (window as any).__mock;
    mock.tickets.push({ ...mock.tickets[0], id: 't-new', description: 'Nouveau ticket', status: 'new' });
  });
  await page.clock.fastForward(61_000);
  await page.waitForFunction(() => document.querySelectorAll('[data-testid="admin-ticket"]').length === 3);

  await page.getByTestId('admin-ticket').filter({ hasText: 'Le bouton Envoyer' }).click();
  const detail = page.getByTestId('admin-ticket-detail');
  await detail.waitFor();
  await detail.getByPlaceholder("Répondre à l'utilisateur…").fill('Réponse pas encore envoyée');
  await detail.getByPlaceholder('ex. 0.5.1').fill('0.5.2');

  await changeOnServer(page, 'seen', false);
  await page.clock.fastForward(61_000);
  await detail.getByText('Pouvez-vous réessayer ?').waitFor();
  expect(await detail.getByLabel('Statut').inputValue()).toBe('seen');
  expect(await detail.getByPlaceholder("Répondre à l'utilisateur…").inputValue()).toBe('Réponse pas encore envoyée');
  expect(await detail.getByPlaceholder('ex. 0.5.1').inputValue()).toBe('0.5.2');
});
