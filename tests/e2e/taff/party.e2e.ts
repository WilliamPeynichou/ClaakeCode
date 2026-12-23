import { test } from '@e2e-dev/web';
import { expect } from 'e2e';
import { openTaff } from './taffMock';

const ROOT = '/home/e2e/Claake Taff';
const FREE = `${ROOT}/Conversations`;
/** A Party hub in memory. `login`: the account of the user, or null. */
const hub = (login: string | null) => `
  const taff = window.__taff, person = (login, isHost = false, presence = 'online') => ({ login, branch: 'main', harness: 'classic', isHost, presence });
  let view = { workspace: '${ROOT}', active: false, partyId: null, slug: null, baseBranch: null, repoFingerprint: 'taff', publishMode: 'manual', maxAutoReplies: 3,
    autoRepliesUsed: 0, shareContextWithAgent: true, members: [], messages: [], connection: 'offline', keyReady: false, localLogin: ${JSON.stringify(login)}, pendingInvites: [] };
  let friends = [{ id: 'f1', login: 'julie', online: true, sameRepo: false, status: 'accepted' }, { id: 'f2', login: 'marc', online: false, sameRepo: false, status: 'pending_in' }];
  let invites = [], count = 0;
  const change = (part) => (view = { ...view, ...part });
  const open = (slug, members) => change({ active: true, partyId: 'p1', slug, members, connection: 'connected', keyReady: true });
  const message = (senderLogin, body, origin = 'human') => ({ id: 'm' + ++count, senderLogin, kind: 'chat', body, claimedFiles: [], origin, createdAtMs: Date.now(), seenBy: [] });
  const tell = (state = view) => taff.emit('party-updated', { workspace: state.workspace, state });
  Object.assign(taff.handlers, {
    party_get_state: () => view, party_list_friends: () => friends, party_list_invites: () => invites,
    account_sign_in: () => (change({ localLogin: 'claire' }), { signedIn: true, login: 'claire' }),
    party_create: ({ slug }) => open(slug, [person('claire', true)]),
    party_invite: ({ login }) => change({ pendingInvites: [{ login, expiresAtMs: Date.now() + 3e5 }] }),
    party_respond_invite: ({ accept }) => (invites = [], accept ? open('Sortie de juin', [person('julie', true), person('claire')]) : view),
    party_accept_friend: () => (friends = friends.map((f) => ({ ...f, status: 'accepted' }))),
    party_post_message: ({ body, origin }) => change({ messages: [...view.messages, message('claire', body, origin)] }),
    party_set_policy: ({ shareContext, shareContextWithAgent }) => change({ shareContextWithAgent: shareContext ?? shareContextWithAgent }),
    party_update_presence: () => view, party_mark_seen: () => view,
    party_leave: () => change({ active: false, slug: null, members: [], messages: [], connection: 'offline' }),
  });
  taff.party = {
    joins: (login) => tell(change({ members: [...view.members, person(login)], pendingInvites: [] })),
    says: (login, body) => tell(change({ messages: [...view.messages, message(login, body)] })),
    elsewhere: () => tell({ ...view, workspace: '/work/app', slug: 'autre', active: false }),
    invited: (taffOne = true) => {
      invites = [{ id: 'i1', partyId: 'p1', slug: 'Sortie de juin', fromLogin: 'julie', repoFingerprint: taffOne ? 'taff' : 'code', expiresAtMs: Date.now() + 3e5, taff: taffOne }];
      taff.emit('party-invites', { invites });
      taff.emit('party-invite-received', invites[0]);
    },
  };`;
const calls = (page: any, cmd: string) => page.evaluate(`window.__taff.calls.filter((c) => c.cmd === '${cmd}').map((c) => c.args)`);
const menu = (page: any, name: string) => page.locator('.taff-side__page').filter({ hasText: name });
const shots = async (page: any, name: string) => {
  for (const theme of ['light', 'dark']) {
    await page.evaluate(`document.documentElement.setAttribute('data-theme', '${theme}')`);
    await page.waitForTimeout(250);
    await page.screenshot({ path: `.e2e/shots/party-${name}-${theme}.png` });
  }
  await page.evaluate("document.documentElement.setAttribute('data-theme', 'light')");
};

test('Party in Taff: without an account, sign in or talk by link', async ({ app, screen }) => {
  const page = await openTaff(app, {}, hub(null));
  await menu(page, 'Party').click();
  await expect(screen.getByText('Se connecter avec GitHub')).toBeVisible();
  await shots(page, 'out');
  await screen.getByText('Discuter par lien, sans compte').tap();
  await page.locator('.taff-side__page[aria-current]').filter({ hasText: 'Discussions' }).waitFor();
  await menu(page, 'Party').click();
  await screen.getByText('Se connecter avec GitHub').tap();
  await expect(screen.getByText('Lancer la Party')).toBeVisible();
});

test('Party in Taff: start one, invite a friend, and talk', async ({ app, screen }) => {
  const page = await openTaff(app, {}, hub('claire'));
  await menu(page, 'Party').click();
  await page.locator('.taff-party input').fill('Sortie de juin');
  await shots(page, 'new');
  await screen.getByText('Lancer la Party').tap();
  // One Party for all the projects: the folder of the free conversations stands for all.
  expect(await calls(page, 'party_create')).toEqual([{ workspacePath: FREE, slug: 'Sortie de juin', harness: 'classic', loginOverride: null }]);
  await expect(screen.getByText('Personne n\'a encore écrit.', { exact: false })).toBeVisible();

  const tab = (name: string) => page.locator('.taff-party [role="tab"]').filter({ hasText: name });
  await tab('Amis').click();
  await page.locator('.xblade-player-row').filter({ hasText: '@julie' }).locator('button').click();
  await expect(screen.getByText('Invitation envoyée')).toBeVisible();
  await page.evaluate("window.__taff.party.joins('julie'); window.__taff.party.joins('omar')");
  expect(await page.locator('.taff-party__people .blob-avatar').count()).toBe(3);
  await shots(page, 'people');
  await page.locator('[role="switch"][aria-label="Claaky lit le chat commun"]').click();
  await page.locator('[role="switch"][aria-label="Claaky lit le chat commun"][aria-checked="false"]').waitFor();

  // A message that comes in while the chat is closed waits in the menu; a Party of Claake Code changes nothing here.
  await menu(page, 'Méthodes').click();
  await page.evaluate("window.__taff.party.says('julie', 'Le car part à 8 h, qui prévient les parents ?'); window.__taff.party.elsewhere()");
  await menu(page, 'Party').locator('.taff-side__count').getByText('1', { exact: true }).waitFor();
  await menu(page, 'Party').click();
  await page.locator('.taff-party textarea').fill('Je m\'en occupe ce soir.');
  await page.locator('.taff-party textarea').press('Enter');
  await page.locator('.xblade-bubble--mine').getByText('Je m\'en occupe ce soir.').waitFor();
  await shots(page, 'chat');
  expect(await menu(page, 'Party').locator('.taff-side__count').count()).toBe(0);

  await screen.getByText('Demander à Claaky').tap();
  await page.waitForFunction(() => [...document.querySelectorAll('textarea')].some((t) => t.value.includes('@julie écrit dans notre Party : « Le car part à 8 h')));
});

test('Party in Taff: an answer of Claaky goes to the shared chat once it is shortened', async ({ app, screen }) => {
  const page = await openTaff(app, {}, `${hub('claire')} taff.handlers.party_create({ slug: 'Rentrée' });`);
  const composer = page.locator('.taff-chat textarea').first();
  await composer.fill('Résume la réunion');
  await composer.press('Enter');
  await page.evaluate('window.__taff.finish()');
  await screen.getByText('Envoyer à la Party').tap();
  await expect(screen.getByText('Envoyer à « Rentrée »')).toBeVisible();
  await page.screenshot({ path: '.e2e/shots/party-send.png' });
  await page.locator('.taff-dialog textarea').fill('Réunion lundi à 10 h.');
  await page.locator('.taff-dialog button[type="submit"]').click();
  await expect(screen.getByText('Envoyé dans le chat commun.')).toBeVisible();
  // The user changed the words: they are theirs.
  expect(await calls(page, 'party_post_message')).toEqual([{ workspacePath: FREE, kind: 'chat', body: 'Réunion lundi à 10 h.', claimedFiles: [], origin: 'human' }]);
});

test('Party in Taff: an invitation shows over any page and can be joined', async ({ app, screen }) => {
  const page = await openTaff(app, {}, hub('claire'));
  await page.evaluate('window.__taff.party.invited()');
  await page.locator('.taff-party-invite').waitFor();
  await page.screenshot({ path: '.e2e/shots/party-invite.png' });
  await page.locator('.taff-party-invite button').first().click();
  await screen.getByText('Rejoindre', { exact: true }).tap();
  await page.locator('.taff-party h1').getByText('Sortie de juin').waitFor();
  expect(await calls(page, 'party_respond_invite')).toEqual([{ workspacePath: FREE, inviteId: 'i1', accept: true, harness: 'classic' }]);
});

test('Party in Taff: an invitation from Claake Code cannot be joined here', async ({ app, screen }) => {
  const page = await openTaff(app, {}, hub('claire'));
  await page.evaluate('window.__taff.party.invited(false)');
  await menu(page, 'Party').click();
  await expect(screen.getByText('Cette Party est dans Claake Code : ouvre-la depuis le mode Code.')).toBeVisible();
  expect(await page.locator('.xblade-invite button').first().isDisabled()).toBe(true);
});
