import { useEffect, useRef, useState, type FormEvent } from "react";
import { Icon } from "@iconify/react";
import { BlobAvatar, shortRelativeTime } from "../../components/BlobAvatar";
import { api } from "../../lib/ipc";
import {
  friendInviteAction, inviteMinutesLeft, isSameRepoInvite, MAX_PARTY_MEMBERS, MAX_PARTY_MESSAGE_CHARS, seenByOthers, sortFriendsForLobby,
  type PartyInvite, type PartyMemberView, type PartyMessageView, type PartyStateView,
} from "../../lib/party";
import type { SliceProps } from "../slices";
import { Crew } from "../ui/Crew";
import { useText } from "../useText";
import { useTaffParty } from "./context";
import { PARTY_TEXT } from "./text";
import "./party.css";

type T = (typeof PARTY_TEXT)["fr"];
type TabId = "party" | "friends" | "chat";
const TAB_ICON: Record<TabId, string> = {
  party: "solar:users-group-rounded-bold-duotone",
  friends: "solar:user-bold-duotone",
  chat: "solar:chat-round-line-bold-duotone",
};

/** The Party of Claake Code, for people who do not write code: friends, a shared chat, and Claaky. */
export function PartyPage({ startChat, openPage }: SliceProps) {
  const t = useText(PARTY_TEXT);
  const party = useTaffParty();
  const { state, watchChat } = party;
  const active = Boolean(state?.active);
  const [tab, setTab] = useState<TabId>(active ? "chat" : "party");

  // The shared chat opens as soon as there is a Party.
  const wasActive = useRef(active);
  useEffect(() => {
    if (active !== wasActive.current) setTab(active ? "chat" : "party");
    wasActive.current = active;
  }, [active]);
  useEffect(() => {
    watchChat(active && tab === "chat");
    return () => watchChat(false);
  }, [active, tab, watchChat]);

  if (!state) return null;
  const me = state.localLogin?.toLowerCase();
  if (!me) return <SignIn onSignedIn={party.reload} onByLink={() => openPage("discussions")} />;
  const counts: Record<TabId, string> = {
    party: `${active ? state.members.length : 0}/${MAX_PARTY_MEMBERS}`,
    friends: String(party.friends.length),
    chat: String(state.messages.length),
  };
  return (
    <section className="taff-party">
      <div className="xblade-shell">
        <header className="xblade-topbar">
          <h1 className="xblade-topbar__title">{active ? state.slug : t.title}</h1>
          <span className="xblade-topbar__avatar" title={`@${me}`}>
            <BlobAvatar seed={me} size={44} />
            <span className="xblade-topbar__avatar-dot" data-status={party.presence} />
          </span>
          <span className="xblade-topbar__clock">{active && t.line[state.connection]}</span>
        </header>
        <div className="xblade-card">
          <div className="xblade-tabs-bar">
            <div className="xblade-tabs" role="tablist" aria-label={t.title}>
              {(Object.keys(TAB_ICON) as TabId[]).map((id) => (
                <button key={id} type="button" role="tab" className="xblade-tab" aria-selected={tab === id} data-active={tab === id} onClick={() => setTab(id)}>
                  <Icon icon={TAB_ICON[id]} width={16} height={16} />
                  <span>{t.tabs[id]}</span>
                  <span className="xblade-tab__count">{counts[id]}</span>
                </button>
              ))}
            </div>
          </div>
          {party.error && <div className="xblade-error" role="alert">{t.failed} {party.error}</div>}
          {tab === "party" && <Lobby t={t} state={state} me={me} onInvite={() => setTab("friends")} />}
          {tab === "friends" && <Friends t={t} state={state} onInvited={() => setTab("party")} />}
          {tab === "chat" && <SharedChat t={t} state={state} me={me} onAsk={(message) => startChat(t.quote(message.senderLogin, message.body))} />}
        </div>
      </div>
    </section>
  );
}

function SignIn({ onSignedIn, onByLink }: { onSignedIn: () => void; onByLink: () => void }) {
  const t = useText(PARTY_TEXT);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const signIn = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.accountSignIn();
      onSignedIn();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <section className="taff-party taff-party--out">
      <Crew seed="party" tone="indigo" />
      <h1>{t.title}</h1>
      <p>{t.intro}</p>
      <div>
        <button type="button" className="taff-btn taff-btn--main" disabled={busy} onClick={() => void signIn()}>{t.signIn}</button>
        <button type="button" className="taff-btn" onClick={onByLink}>{t.byLink}</button>
      </div>
      <p role={error ? "alert" : "status"}><small>{error ?? (busy ? t.signingIn : t.signInHint)}</small></p>
    </section>
  );
}

/** Who is there, or a new Party. */
function Lobby({ t, state, me, onInvite }: { t: T; state: PartyStateView; me: string; onInvite: () => void }) {
  const party = useTaffParty();
  const [name, setName] = useState("");
  const create = (event: FormEvent) => {
    event.preventDefault();
    if (name.trim()) void party.create(name.trim());
  };
  return (
    <div className="xblade-body">
      {party.invites.map((invite) => <Invitation key={invite.id} t={t} invite={invite} />)}
      {!state.active ? (
        <form className="taff-party__new" onSubmit={create}>
          <Crew seed={name.trim() || "party"} />
          <p>{t.intro}</p>
          <div>
            <input className="taff-field" value={name} onChange={(e) => setName(e.target.value)} placeholder={t.namePlaceholder} aria-label={t.name} maxLength={40} />
            <button type="submit" className="taff-btn taff-btn--main" disabled={!name.trim()}>{t.start}</button>
          </div>
        </form>
      ) : (
        <>
          <ul className="taff-party__people" aria-label={t.people(state.members.length, MAX_PARTY_MEMBERS)}>
            {state.members.map((member) => <Person key={member.login} t={t} member={member} mine={member.login.toLowerCase() === me} />)}
            {state.pendingInvites.map(({ login }) => (
              <li key={login} data-waiting>
                <BlobAvatar seed={login} size={64} />
                <strong>@{login}</strong>
                <span>{t.invited}</span>
              </li>
            ))}
            {state.members.length < MAX_PARTY_MEMBERS && (
              <li>
                <button type="button" onClick={onInvite}>
                  <span className="taff-party__add"><Icon icon="solar:add-circle-linear" width={28} height={28} /></span>
                  <strong>{t.inviteFriends}</strong>
                </button>
              </li>
            )}
          </ul>
          <label className="taff-party__reads">
            <span>
              <strong>{t.reads}</strong>
              <small>{t.readsHint}</small>
            </span>
            <button type="button" role="switch" className="taff-auto__switch" aria-checked={state.shareContextWithAgent} aria-label={t.reads}
              onClick={() => void party.shareWithAgent(!state.shareContextWithAgent)} />
          </label>
          <button type="button" className="taff-btn taff-party__leave" onClick={() => void party.leave()}>{t.leave}</button>
        </>
      )}
    </div>
  );
}

function Person({ t, member, mine }: { t: T; member: PartyMemberView; mine: boolean }) {
  const presence = member.presence ?? "online";
  return (
    <li data-presence={presence}>
      <span className="taff-party__face">
        <BlobAvatar seed={member.login} size={64} />
        <span className="xblade-player-dot" data-status={presence} />
        {member.isHost && <Icon className="taff-party__crown" icon="solar:crown-star-bold" width={18} height={18} aria-label={t.host} />}
      </span>
      <strong>@{member.login}</strong>
      <span>{mine ? t.me : t.status[presence]}</span>
    </li>
  );
}

function Invitation({ t, invite }: { t: T; invite: PartyInvite }) {
  const party = useTaffParty();
  const here = isSameRepoInvite(invite, party.state);
  return (
    <div className="xblade-invite">
      <BlobAvatar seed={invite.fromLogin} size={40} />
      <span className="xblade-player-text">
        <span className="xblade-invite__title">{t.invites(invite.fromLogin, invite.slug)}</span>
        <span className="xblade-activity">{here ? t.expires(inviteMinutesLeft(invite, Date.now())) : t.fromCode}</span>
      </span>
      <span className="xblade-row-end">
        <button type="button" className="taff-btn taff-btn--main" disabled={!here} onClick={() => void party.respond(invite.id, true)}>{t.join}</button>
        <button type="button" className="taff-btn" onClick={() => void party.respond(invite.id, false)}>{t.decline}</button>
      </span>
    </div>
  );
}

function Friends({ t, state, onInvited }: { t: T; state: PartyStateView; onInvited: () => void }) {
  const party = useTaffParty();
  const [login, setLogin] = useState("");
  const add = async (event: FormEvent) => {
    event.preventDefault();
    if (login.trim() && (await party.addFriend(login.trim()))) setLogin("");
  };
  return (
    <div className="xblade-body">
      <form className="taff-party__add-friend" onSubmit={(event) => void add(event)}>
        <input className="taff-field" value={login} onChange={(e) => setLogin(e.target.value)} placeholder={t.addFriend} aria-label={t.addFriend} />
        <button type="submit" className="taff-btn taff-btn--main" disabled={!login.trim()}>{t.add}</button>
      </form>
      {party.friends.length === 0 && <p className="xblade-chat__empty">{t.noFriends}</p>}
      {sortFriendsForLobby(party.friends).map((friend) => {
        const action = friendInviteAction(friend, state);
        return (
          <div className="xblade-player-row" key={friend.id}>
            <span className="xblade-player-avatar">
              <BlobAvatar seed={friend.login} size={36} />
              <span className="xblade-player-dot" data-status={friend.online ? "online" : "offline"} />
            </span>
            <span className="xblade-player-text">
              <span className="xblade-gamertag">@{friend.login}</span>
              <span className="xblade-activity">{friend.online ? t.status.online : t.status.offline}</span>
            </span>
            <span className="xblade-row-end">
              {friend.status === "pending_in" ? (
                <button type="button" className="taff-btn taff-btn--main" onClick={() => void party.acceptFriend(friend.id)}>{t.accept}</button>
              ) : (
                <button type="button" className="taff-btn" disabled={friend.status === "pending_out" || action !== "invite"}
                  onClick={() => void party.invite(friend.login).then((sent) => sent && onInvited())}>
                  {friend.status === "pending_out" ? t.asked : t.friend[action]}
                </button>
              )}
            </span>
          </div>
        );
      })}
    </div>
  );
}

function SharedChat({ t, state, me, onAsk }: { t: T; state: PartyStateView; me: string; onAsk: (message: PartyMessageView) => void }) {
  const party = useTaffParty();
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // In recent browsers this returns a promise, which an effect must not return.
    void end.current?.scrollIntoView({ block: "end" });
  }, [state.messages.length]);
  const send = async () => {
    if (!text.trim() || sending) return;
    setSending(true);
    if (await party.post("chat", text.trim(), [], false)) setText("");
    setSending(false);
  };
  return (
    <div className="xblade-chat">
      <div className="xblade-chat__feed">
        {(!state.active || state.messages.length === 0) && (
          <div className="taff-party__quiet">
            <Crew seed={state.slug ?? "party"} />
            <p>{state.active ? t.empty : t.noParty}</p>
          </div>
        )}
        {state.messages.map((message) => {
          const mine = message.senderLogin.toLowerCase() === me;
          const readers = seenByOthers(message);
          return (
            <div key={message.id} className={mine ? "xblade-msg-row xblade-msg-row--mine" : "xblade-msg-row"}>
              {!mine && <BlobAvatar seed={message.senderLogin} size={36} />}
              <article className={mine ? "xblade-bubble xblade-bubble--mine" : "xblade-bubble"}>
                <header className="xblade-bubble__head">
                  <span className="xblade-bubble__author">{mine ? t.me : `@${message.senderLogin}`}</span>
                  {message.origin !== "human" && <span className="xblade-bubble__kind">{t.byClaaky}</span>}
                  <time>{shortRelativeTime(message.createdAtMs)}</time>
                </header>
                <div className="xblade-bubble__body">{message.body}</div>
                {!mine && <button type="button" className="taff-party__ask" onClick={() => onAsk(message)}>{t.ask}</button>}
                {mine && readers.length > 0 && <small>{t.seen(readers.map((reader) => `@${reader.login}`).join(", "))}</small>}
              </article>
            </div>
          );
        })}
        <div ref={end} />
      </div>
      {state.active && (
        <form className="xblade-composer-wrap" onSubmit={(event) => {
          event.preventDefault();
          void send();
        }}>
          <div className="xblade-composer">
            <textarea className="xblade-textarea" rows={2} value={text} maxLength={MAX_PARTY_MESSAGE_CHARS} readOnly={sending} placeholder={t.write} aria-label={t.write}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
                e.preventDefault();
                void send();
              }} />
            <div className="xblade-composer__row">
              <small>{text.length > MAX_PARTY_MESSAGE_CHARS * 0.8 && `${text.length}/${MAX_PARTY_MESSAGE_CHARS}`}</small>
              <button type="submit" className="taff-btn taff-btn--main" disabled={!text.trim() || sending}>{t.send}</button>
            </div>
          </div>
        </form>
      )}
    </div>
  );
}
