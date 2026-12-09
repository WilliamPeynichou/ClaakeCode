import { useEffect, useMemo, useState } from "react";
import { Icon } from "@iconify/react";
import type {
  ProdProviderAction,
  ProdProviderDefinition,
  ProdProviderRuntimeStatus,
  ProdSettings,
} from "../types";
import {
  prodAuthLabel,
  prodAuthTone,
  prodCliLabel,
  prodCliTone,
  prodConnectedCount,
  prodErrorMessage,
  prodProviderDotTone,
  prodStatusForProvider,
} from "../lib/prodSettings";
import { useT } from "../lib/i18n";

export type ProdSectionProps = {
  providers: ProdProviderDefinition[];
  settings: ProdSettings;
  loading: boolean;
  busyProviderId: string | null;
  tokenSavingProviderId: string | null;
  status: string | null;
  onRefresh: () => void;
  onConnect: (providerId: string, tokenDraft?: string) => void;
  onDisconnect: (providerId: string) => void;
  onLoginInTerminal: (provider: ProdProviderDefinition) => void;
  onLogoutInTerminal: (provider: ProdProviderDefinition) => void;
  onInstall: (providerId: string) => void;
  onInstallAll: () => void;
  onSaveToken: (providerId: string, token: string) => void;
  onClearToken: (providerId: string) => void;
  onRunAction: (provider: ProdProviderDefinition, action: ProdProviderAction) => void;
  onOpenInstallUrl: (url: string) => void;
};

export function ProdSection({
  providers,
  settings,
  loading,
  busyProviderId,
  tokenSavingProviderId,
  status,
  onRefresh,
  onConnect,
  onDisconnect,
  onLoginInTerminal,
  onLogoutInTerminal,
  onInstall,
  onInstallAll,
  onSaveToken,
  onClearToken,
  onRunAction,
  onOpenInstallUrl,
}: ProdSectionProps) {
  const messages = useT();
  const t = messages.sections.prod;
  const [selectedProviderId, setSelectedProviderId] = useState<string>(
    providers[0]?.id ?? "",
  );
  const connectedCount = prodConnectedCount(settings);
  const installableCount = useMemo(
    () =>
      providers.filter((provider) => {
        if (!provider.installCommand) return false;
        const providerStatus = prodStatusForProvider(settings, provider.id);
        return providerStatus.cliStatus !== "installed";
      }).length,
    [providers, settings],
  );
  const selectedProvider =
    providers.find((provider) => provider.id === selectedProviderId) ?? providers[0] ?? null;
  const selectedStatus = selectedProvider
    ? prodStatusForProvider(settings, selectedProvider.id)
    : null;

  useEffect(() => {
    if (providers.some((provider) => provider.id === selectedProviderId)) return;
    setSelectedProviderId(providers[0]?.id ?? "");
  }, [providers, selectedProviderId]);

  return (
    <>
      <header className="settings-pane__header">
        <div className="settings-pane__header-text">
          <h1 className="settings-pane__title">Prod</h1>
          <p className="settings-pane__subtitle">
            {loading ? t.checkingClis : t.connectedCount(connectedCount, providers.length)}
          </p>
        </div>
        <div className="settings-pane__actions">
          {status && (
            <span
              className="settings-pane__status"
              data-tone={status === messages.settings.pane.refreshed || status === messages.common.saved ? "ok" : "pending"}
            >
              {status}
            </span>
          )}
          {installableCount > 0 && (
            <button
              type="button"
              className="settings-pane__btn"
              data-primary="true"
              onClick={onInstallAll}
              disabled={loading || busyProviderId !== null}
            >
              <Icon icon="solar:download-minimalistic-linear" width={13} height={13} />
              <span>{t.installAll(installableCount)}</span>
            </button>
          )}
          <button
            type="button"
            className="settings-pane__btn"
            onClick={onRefresh}
            disabled={loading || busyProviderId !== null}
          >
            <Icon icon="solar:refresh-linear" width={13} height={13} />
            <span>{loading ? t.refreshing : t.refresh}</span>
          </button>
        </div>
      </header>

      <div className="settings-pane__body settings-pane__body--prod">
        <div className="settings-pane__prod-tabs" role="tablist" aria-label={t.tabsLabel}>
          {providers.map((provider) => {
            const providerStatus = prodStatusForProvider(settings, provider.id);
            return (
              <button
                type="button"
                key={provider.id}
                role="tab"
                aria-selected={selectedProvider?.id === provider.id ? "true" : "false"}
                className="settings-pane__prod-tab"
                data-active={selectedProvider?.id === provider.id ? "true" : "false"}
                data-on={providerStatus.authStatus === "connected" ? "true" : "false"}
                onClick={() => setSelectedProviderId(provider.id)}
                title={`${provider.name} · ${provider.cli}`}
              >
                <span
                  className="settings-pane__nav-list-item-dot"
                  data-tone={prodProviderDotTone(providerStatus)}
                  aria-hidden
                />
                <Icon
                  icon={provider.icon}
                  width={14}
                  height={14}
                  className="settings-pane__nav-list-item-glyph"
                />
                <span className="settings-pane__prod-tab-name">{provider.name}</span>
              </button>
            );
          })}
        </div>

        <main className="settings-pane__detail-pane settings-pane__prod-detail-pane">
          {selectedProvider && selectedStatus ? (
            <ProdProviderEditor
              provider={selectedProvider}
              status={selectedStatus}
              busy={busyProviderId === selectedProvider.id}
              savingToken={tokenSavingProviderId === selectedProvider.id}
              disabled={loading}
              onConnect={onConnect}
              onDisconnect={onDisconnect}
              onLoginInTerminal={onLoginInTerminal}
              onLogoutInTerminal={onLogoutInTerminal}
              onInstall={onInstall}
              onSaveToken={onSaveToken}
              onClearToken={onClearToken}
              onRunAction={onRunAction}
              onOpenInstallUrl={onOpenInstallUrl}
            />
          ) : (
            <div className="settings-pane__empty settings-pane__empty--main">
              <Icon icon="solar:cloud-check-linear" width={22} height={22} />
              <span className="settings-pane__empty-title">{t.noProviders}</span>
              <span className="settings-pane__empty-sub">
                {t.noProvidersHint}
              </span>
            </div>
          )}
        </main>
      </div>
    </>
  );
}

function ProdProviderEditor({
  provider,
  status,
  busy,
  savingToken,
  disabled,
  onConnect,
  onDisconnect,
  onLoginInTerminal,
  onLogoutInTerminal,
  onInstall,
  onSaveToken,
  onClearToken,
  onRunAction,
  onOpenInstallUrl,
}: {
  provider: ProdProviderDefinition;
  status: ProdProviderRuntimeStatus;
  busy: boolean;
  savingToken: boolean;
  disabled: boolean;
  onConnect: (providerId: string, tokenDraft?: string) => void;
  onDisconnect: (providerId: string) => void;
  onLoginInTerminal: (provider: ProdProviderDefinition) => void;
  onLogoutInTerminal: (provider: ProdProviderDefinition) => void;
  onInstall: (providerId: string) => void;
  onSaveToken: (providerId: string, token: string) => void;
  onClearToken: (providerId: string) => void;
  onRunAction: (provider: ProdProviderDefinition, action: ProdProviderAction) => void;
  onOpenInstallUrl: (url: string) => void;
}) {
  const t = useT().sections.prod;
  const [tokenDraft, setTokenDraft] = useState("");
  const [tokenVisible, setTokenVisible] = useState(false);
  const [confirmActionId, setConfirmActionId] = useState<string | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);
  const connected = status.authStatus === "connected";
  const cliMissing = status.cliStatus === "missing";
  const tokenSupported = Boolean(provider.tokenEnvVar);
  const authModes = useMemo(
    () => provider.authModes.map((mode) => (mode === "oauth" ? t.authOauth : t.authToken)).join(" + "),
    [provider.authModes, t],
  );
  const error = localError ?? status.error;

  useEffect(() => {
    setTokenDraft("");
    setTokenVisible(false);
    setConfirmActionId(null);
    setLocalError(null);
  }, [provider.id]);

  useEffect(() => {
    if (!confirmActionId) return;
    const id = window.setTimeout(() => setConfirmActionId(null), 3500);
    return () => window.clearTimeout(id);
  }, [confirmActionId]);

  const saveToken = () => {
    const token = tokenDraft.trim();
    if (!token) return;
    onSaveToken(provider.id, token);
    setTokenDraft("");
    setTokenVisible(false);
  };

  const connect = () => {
    const draft = tokenDraft.trim();
    onConnect(provider.id, draft || undefined);
    if (draft) {
      setTokenDraft("");
      setTokenVisible(false);
    }
  };

  const runAction = (action: ProdProviderAction) => {
    if (action.requiresConfirmation && confirmActionId !== action.id) {
      setConfirmActionId(action.id);
      return;
    }
    setConfirmActionId(null);
    onRunAction(provider, action);
  };

  return (
    <div className="settings-pane__detail settings-pane__prod-detail">
      <div className="settings-pane__detail-head settings-pane__prod-detail-head">
        <div className="settings-pane__prod-title">
          <span className="settings-pane__provider-mark settings-pane__prod-mark" aria-hidden>
            <Icon icon={provider.icon} width={24} height={24} />
          </span>
          <div>
            <div className="settings-pane__detail-title">{provider.name}</div>
            <div className="settings-pane__prod-subtitle">
              CLI <code>{provider.cli}</code>
              {provider.cliAliases && provider.cliAliases.length > 0
                ? ` / ${provider.cliAliases.join(" / ")}`
                : ""}
            </div>
          </div>
        </div>
        <div className="settings-pane__prod-head-actions">
          <span className="settings-pane__chip" data-tone={prodCliTone(status.cliStatus)}>
            <span className="settings-pane__chip-dot" />
            {prodCliLabel(status.cliStatus)}
          </span>
          <span className="settings-pane__chip" data-tone={prodAuthTone(status.authStatus)}>
            <span className="settings-pane__chip-dot" />
            {prodAuthLabel(status.authStatus)}
          </span>
        </div>
      </div>

      <div className="settings-pane__detail-body settings-pane__prod-form">
        <div className="settings-pane__database-help">
          <Icon icon="solar:shield-warning-linear" width={14} height={14} />
          <span>
            {t.terminalNote}
          </span>
        </div>

        <div className="settings-pane__database-summary">
          <span className="settings-pane__chip" data-tone="pending">{authModes || t.bestEffort}</span>
          {provider.authCheckCommand && (
            <span className="settings-pane__chip" data-tone="pending">
              {t.check}<code>{provider.authCheckCommand}</code>
            </span>
          )}
          {status.identity && (
            <span className="settings-pane__chip" data-tone="ok">
              <span className="settings-pane__chip-dot" />
              {status.identity}
            </span>
          )}
          {status.tokenConfigured && (
            <span className="settings-pane__chip" data-tone="ok">
              <span className="settings-pane__chip-dot" />
              {t.tokenSaved}{status.tokenPreview ? ` (${status.tokenPreview})` : ""}
            </span>
          )}
        </div>

        {error && (
          <div className="settings-pane__provider-error">{prodErrorMessage(error)}</div>
        )}

        {cliMissing && (
          <div className="settings-pane__database-warning settings-pane__prod-install-warning">
            <span>
              {t.cliNotDetectedPre}<code>{provider.cli}</code>{t.cliNotDetectedPost}
              {provider.installCommand ? (
                <>
                  {t.installWith}<code>{provider.installCommand}</code>.
                </>
              ) : (
                <>{t.installBefore}</>
              )}
            </span>
            <div className="settings-pane__prod-install-actions">
              {provider.installCommand && (
                <button
                  type="button"
                  className="settings-pane__btn"
                  data-primary="true"
                  onClick={() => onInstall(provider.id)}
                  disabled={disabled || busy}
                >
                  <Icon
                    icon={busy ? "solar:refresh-linear" : "solar:download-minimalistic-linear"}
                    width={13}
                    height={13}
                  />
                  <span>{busy ? t.installing : t.installCli}</span>
                </button>
              )}
              {provider.installUrl && (
                <button
                  type="button"
                  className="settings-pane__btn"
                  onClick={() => onOpenInstallUrl(provider.installUrl)}
                >
                  <Icon icon="solar:external-link-linear" width={13} height={13} />
                  <span>{t.installDocs}</span>
                </button>
              )}
            </div>
          </div>
        )}

        <div className="settings-pane__database-block settings-pane__prod-auth-block">
          <div className="settings-pane__tool-group-head">
            <h2>{t.connection}</h2>
            <span>{t.hiddenFlow}</span>
          </div>
          {tokenSupported && (
            <label className="settings-pane__tool-credential settings-pane__prod-token-field">
              <span className="settings-pane__tool-credential-label">
                {provider.tokenEnvVar}
              </span>
              <div className="settings-pane__tool-credential-field">
                <input
                  type={tokenVisible ? "text" : "password"}
                  value={tokenDraft}
                  placeholder={
                    status.tokenConfigured
                      ? t.tokenStoredPlaceholder
                      : t.tokenPlaceholder
                  }
                  autoComplete="off"
                  spellCheck={false}
                  onChange={(event) => {
                    setTokenDraft(event.target.value);
                    setLocalError(null);
                  }}
                  disabled={disabled || busy || savingToken}
                />
                <div className="settings-pane__tool-credential-actions">
                  <button
                    type="button"
                    className="settings-pane__icon-btn"
                    onClick={() => setTokenVisible((current) => !current)}
                    title={tokenVisible ? t.hideToken : t.showToken}
                    aria-label={tokenVisible ? t.hideToken : t.showToken}
                    disabled={disabled || !tokenDraft}
                  >
                    <Icon
                      icon={tokenVisible ? "solar:eye-closed-linear" : "solar:eye-linear"}
                      width={13}
                      height={13}
                    />
                  </button>
                </div>
              </div>
            </label>
          )}
          <div className="settings-pane__prod-auth-actions">
            {tokenSupported && (
              <button
                type="button"
                className="settings-pane__btn"
                onClick={saveToken}
                disabled={disabled || busy || savingToken || tokenDraft.trim().length === 0}
              >
                <Icon icon={savingToken ? "solar:refresh-linear" : "solar:diskette-linear"} width={13} height={13} />
                <span>{savingToken ? t.saving : t.saveToken}</span>
              </button>
            )}
            {status.tokenConfigured && tokenSupported && (
              <button
                type="button"
                className="settings-pane__btn"
                onClick={() => onClearToken(provider.id)}
                disabled={disabled || busy || savingToken}
              >
                <Icon icon="solar:trash-bin-trash-linear" width={13} height={13} />
                <span>{t.clearToken}</span>
              </button>
            )}
            {connected ? (
              <button
                type="button"
                className="settings-pane__btn"
                onClick={() => onLogoutInTerminal(provider)}
                disabled={disabled || cliMissing}
              >
                <Icon icon="solar:logout-2-linear" width={13} height={13} />
                <span>{t.logoutTerminal}</span>
              </button>
            ) : (
              <>
                <button
                  type="button"
                  className="settings-pane__btn"
                  data-primary="true"
                  onClick={() => onLoginInTerminal(provider)}
                  disabled={disabled || cliMissing}
                >
                  <Icon icon="solar:login-2-linear" width={13} height={13} />
                  <span>{t.loginTerminal}</span>
                </button>
                {status.tokenConfigured && tokenSupported && (
                  <button
                    type="button"
                    className="settings-pane__btn"
                    onClick={connect}
                    disabled={disabled || busy || cliMissing}
                  >
                    <Icon
                      icon={busy ? "solar:refresh-linear" : "solar:shield-check-linear"}
                      width={13}
                      height={13}
                    />
                    <span>{busy ? t.verifying : t.verifyToken}</span>
                  </button>
                )}
              </>
            )}
          </div>
        </div>

        <div className="settings-pane__database-block settings-pane__prod-actions-block">
          <div className="settings-pane__tool-group-head">
            <h2>{t.quickActions}</h2>
            <span>{t.injected}</span>
          </div>
          <div className="settings-pane__prod-action-grid">
            {provider.actions.map((action) => {
              const confirming = confirmActionId === action.id;
              return (
                <button
                  type="button"
                  key={action.id}
                  className="settings-pane__btn settings-pane__prod-action"
                  data-primary={confirming ? "true" : undefined}
                  onClick={() => runAction(action)}
                  disabled={!connected || disabled || busy}
                  title={action.command}
                >
                  <Icon
                    icon={confirming ? "solar:danger-triangle-linear" : action.icon || "solar:terminal-linear"}
                    width={13}
                    height={13}
                  />
                  <span>{confirming ? t.confirm : action.label}</span>
                </button>
              );
            })}
          </div>
          {!connected && (
            <div className="settings-pane__prod-actions-hint">
              {t.connectHint}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
