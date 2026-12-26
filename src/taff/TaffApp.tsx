import { useCallback, useEffect, useMemo, useState } from "react";
import { SettingsPane } from "../components/SettingsPane";
import { SimpleUsage } from "./settings/SimpleUsage";
import { SETTINGS_TEXT } from "./settings/text";
import { UpdateBadge } from "../components/UpdateBadge";
import { WindowControls } from "../components/WindowControls";
import { queueComposerText } from "../components/chat/ChatSurface";
import { AppModeSwitch } from "./AppModeSwitch";
import { useLanguage } from "../lib/i18n";
import { TaffChat, type Welcome } from "./chat/TaffChat";
import { CHAT_TEXT } from "./chat/text";
import { companionApi, useCompanion, type Companion } from "./companion/api";
import { COMPANION_TEXT } from "./companion/text";
import { RESEARCH_TEXT } from "./research/text";
import { methodsApi } from "./methods/api";
import { useSpaceChat } from "./chat/useSpaceChat";
import { PartyProvider } from "./party/context";
import { InviteCard } from "./party/PartyExtras";
import { APP_PAGES, COMPANION_TABS, PROJECT_TABS } from "./slices";
import { spacesApi, type TaffHome, type TaffProject } from "./spaces/api";
import { Sidebar } from "./spaces/Sidebar";
import { SPACES_TEXT } from "./spaces/text";
import { useSpacesText } from "./spaces/useSpacesText";
import { hasStarted, setStarted, Start } from "./start/Start";
import { setAppMode, type AppMode } from "./appMode";
import { usePresent } from "./usePresent";
import { useText } from "./useText";
import "./taff.css";

type SpacesMode = Exclude<AppMode, "code">;
const NEW_CHAT = "new";

/** Projects and conversations for everyday work or for research, on the backend of Claake Code. */
export function TaffApp({ mode }: { mode: SpacesMode }) {
  const t = useText(SPACES_TEXT);
  const [all, setAll] = useState<TaffHome | null>(null);
  /** Open space of each mode. */
  const [paths, setPaths] = useState<Partial<Record<SpacesMode, string>>>({});
  const [error, setError] = useState(false);
  const [pendingChat, setPendingChat] = useState<string | null>(null);
  /** Text for the new conversation to come. */
  const [request, setRequest] = useState<string | null>(null);
  /** The first steps: for a newcomer, or because the user asked for an example. */
  const [start, setStart] = useState<"first" | "asked" | null>(() => (hasStarted() ? null : "first"));
  const companion = useCompanion();

  const loadHome = useCallback(async () => {
    try {
      setAll(await spacesApi.home());
      setError(false);
    } catch (err) {
      console.error(err);
      setError(true);
    }
  }, []);
  useEffect(() => void loadHome(), [loadHome]);

  const modeOf = (path: string): SpacesMode =>
    path === all?.researchPath || all?.projects.some((project) => project.path === path && project.kind === "research") ? "research" : "taff";
  const home = all && {
    ...all,
    freePath: mode === "research" ? all.researchPath : all.freePath,
    projects: all.projects.filter((project) => (project.kind === "research") === (mode === "research")),
  };
  const spacePath = paths[mode] ?? home?.freePath;
  const setSpacePath = (path: string) => setPaths((current) => ({ ...current, [mode]: path }));
  /** From an automation, the conversation can be in the other mode. */
  const openChat = (path: string, id: string | typeof NEW_CHAT) => {
    const target = modeOf(path);
    setPendingChat(id);
    setPaths((current) => ({ ...current, [target]: path }));
    setAppMode(target);
  };
  const starting = mode === "taff" && home && (start === "asked" || (start === "first" && home.projects.length === 0));
  const leaveStart = () => {
    setStarted();
    setStart(null);
  };
  const openExample = (project: TaffProject, text: string) => {
    leaveStart();
    setRequest(text);
    void loadHome();
    openChat(project.path, NEW_CHAT);
  };

  return (
    <div className="taff">
      <div className="titlebar" data-tauri-drag-region>
        <div className="titlebar__actions taff-switch" data-tauri-drag-region>
          <AppModeSwitch />
        </div>
        <div className="titlebar__end" data-tauri-drag-region>
          <UpdateBadge />
        </div>
        <WindowControls />
      </div>
      {error && (
        <div className="taff-failed" role="alert">
          <p>{t.failed}</p>
          <button type="button" className="taff-btn" onClick={() => void loadHome()}>{t.retry}</button>
        </div>
      )}
      {starting && <Start freePath={home.freePath} onExample={openExample} onSkip={leaveStart} />}
      {all && home && spacePath && !starting && (
        <PartyProvider path={all.freePath}>
          <Space key={spacePath} mode={mode} home={home} companion={companion} spacePath={spacePath} onOpenSpace={setSpacePath} reloadHome={loadHome}
            pendingChat={pendingChat} request={request} onOpenChat={openChat} onAskExample={() => setStart("asked")}
            onChatOpened={() => {
              setPendingChat(null);
              setRequest(null);
            }} />
        </PartyProvider>
      )}
    </div>
  );
}

function Space({ mode, home, companion, spacePath, onOpenSpace, reloadHome, pendingChat, request, onOpenChat, onAskExample, onChatOpened }: {
  mode: SpacesMode;
  home: TaffHome;
  companion: Companion | null;
  spacePath: string;
  onOpenSpace: (path: string) => void;
  reloadHome: () => Promise<void>;
  /** A conversation to show as soon as this space is loaded, or `NEW_CHAT`. */
  pendingChat: string | null;
  request: string | null;
  onOpenChat: (spacePath: string, id: string) => void;
  onAskExample: () => void;
  onChatOpened: () => void;
}) {
  const t = useSpacesText();
  const simpleSettings = useText(SETTINGS_TEXT);
  const chat = useSpaceChat(spacePath);
  const language = useLanguage();
  const [page, setPage] = useState<string | null>(null);
  /** The settings open on this section when a message sends there. */
  const [settingsAt, setSettingsAt] = useState<"localAi">();
  const [tab, setTab] = useState("chat");
  const [asked, setAsked] = useState<string | null>(null);
  const project = home.projects.find((entry) => entry.path === spacePath) ?? null;
  const research = mode === "research";
  const withClaaky = spacePath === home.companionPath;
  // The quick questions of the research have tabs too: their sources must be visible.
  const title = withClaaky ? "Claaky" : project?.name ?? (research ? t.noProject : null);
  const tabs = withClaaky ? COMPANION_TABS
    : PROJECT_TABS.filter((entry) => !entry.researchOnly || research);

  const showChat = () => {
    setPage(null);
    setTab("chat");
  };
  const { boot, select } = chat;
  const ready = boot !== null;
  const activeId = boot?.activeConversation.id;
  useEffect(() => {
    if (!pendingChat || !ready) return;
    showChat();
    // A new conversation never opens with Claaky.
    if (withClaaky) setAsked(pendingChat);
    else if (pendingChat === NEW_CHAT) chat.create().then((id) => id && request && queueComposerText(id, request)).catch(console.error);
    else select(pendingChat).catch(console.error);
    onChatOpened();
  }, [pendingChat, ready, select, onChatOpened]);

  // With Claaky there is one conversation, except while an automation waits for an answer in its own.
  const main = withClaaky ? companion?.conversation : undefined;
  const wanted = boot?.conversations.some(({ id }) => id === asked) ? asked : main;
  const settled = !withClaaky || (wanted !== undefined && activeId === wanted);
  const running = activeId !== undefined && chat.running.has(activeId);
  useEffect(() => {
    // Read again when Claaky adds something by itself; a running turn shows its own messages.
    if (withClaaky && wanted && ready && !(settled && running)) select(wanted).catch(console.error);
  }, [withClaaky, wanted, companion, ready, settled, running, select]);
  const reading = usePresent() && main !== undefined && activeId === main && !page && tab === "chat";
  useEffect(() => {
    if (reading && companion?.unread) companionApi.seen().catch(console.error);
  }, [reading, companion]);

  const newChat = async () => {
    showChat();
    return chat.create();
  };
  const slice = page
    ? APP_PAGES.find((entry) => entry.id === page)
    : tabs.find((entry) => entry.id === tab);
  const sliceProps = {
    spacePath,
    projectId: project?.id ?? null,
    openConversation: onOpenChat,
    openPage: setPage,
    startChat: (text: string) => void newChat().then((id) => id && queueComposerText(id, text)).catch(console.error),
  };

  const everyday = useText(CHAT_TEXT);
  const inResearch = useText(RESEARCH_TEXT);
  const claaky = useText(COMPANION_TEXT);
  const welcome = useMemo<Welcome>(() => {
    if (withClaaky) {
      const starts = [
        { label: claaky.startFollow, run: () => setTab("follow") },
        { label: claaky.startLook, run: () => void companionApi.look().catch(console.error) },
      ];
      return { ...claaky, starts };
    }
    if (!research) return { ...everyday, starts: [] };
    const starts = inResearch.starts.map(({ label, text }) => ({ label, run: () => activeId && queueComposerText(activeId, text) }));
    return { ...inResearch, starts };
  }, [withClaaky, research, claaky, everyday, inResearch, activeId]);

  return (
    <div className="taff-body">
      <Sidebar
        home={home}
        spacePath={spacePath}
        page={page}
        chat={chat}
        companion={mode === "taff" ? companion : null}
        onOpenSpace={(path) => {
          if (path !== spacePath) return onOpenSpace(path);
          setAsked(null);
          showChat();
        }}
        onOpenPage={(next) => {
          setSettingsAt(undefined);
          setPage(next);
        }}
        onNewChat={() => (withClaaky ? onOpenChat(home.freePath, NEW_CHAT) : void newChat().catch(console.error))}
        onOpenChat={(id) => {
          showChat();
          void chat.select(id).catch(console.error);
        }}
        projectActions={{
          create: async (name, goal, pack) => {
            const created = await spacesApi.create(research ? "research" : "everyday", name, goal);
            if (pack) await methodsApi.installPack(pack, language, created.id).catch(console.error);
            await reloadHome();
            onOpenSpace(created.path);
          },
          example: onAskExample,
          rename: async (id, name) => {
            await spacesApi.rename(id, name);
            await reloadHome();
          },
          archive: async (target) => {
            await spacesApi.archive(target.id);
            if (target.path === spacePath) onOpenSpace(home.freePath);
            await reloadHome();
          },
        }}
      />
      <InviteCard onSee={() => setPage("party")} />
      <main className="taff-main">
        {title && !page && (
          <header className="taff-project">
            <h1>{title}</h1>
            <div role="tablist" aria-label={title}>
              <Tab label={withClaaky ? { fr: "Conversation", en: "Conversation" } : { fr: SPACES_TEXT.fr.conversations, en: SPACES_TEXT.en.conversations }} selected={tab === "chat"} onSelect={() => setTab("chat")} />
              {tabs.map((entry) => (
                <Tab key={entry.id} label={entry.label} selected={tab === entry.id} onSelect={() => setTab(entry.id)} />
              ))}
            </div>
          </header>
        )}
        {chat.error && (
          <div className="taff-failed" role="alert">
            <p>{t.failed}</p>
            <button type="button" className="taff-btn" onClick={chat.load}>{t.retry}</button>
          </div>
        )}
        {/* The chat stays mounted: a draft or a running turn survives a visit to another page. */}
        <div className="taff-chat" hidden={page !== null || tab !== "chat" || !settled}>
          <TaffChat welcome={welcome} methods={!withClaaky} research={research} spacePath={spacePath} projectId={project?.id ?? null} chat={chat}
            onOpenSettings={(section) => {
              setSettingsAt(section === "localAi" ? section : undefined);
              setPage("settings");
            }}
            onOpenMemory={() => (title ? setTab("memory") : setPage("me"))} />
        </div>
        {page === "settings" ? <SettingsPane workspacePath={spacePath} simple={{ ...simpleSettings, first: settingsAt, usage: <SimpleUsage /> }} /> : slice && <slice.Component {...sliceProps} />}
      </main>
    </div>
  );
}

function Tab({ label, selected, onSelect }: { label: { fr: string; en: string }; selected: boolean; onSelect: () => void }) {
  const text = useText(label);
  return <button type="button" role="tab" aria-selected={selected} onClick={onSelect}>{text}</button>;
}
