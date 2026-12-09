import { useState } from "react";
import { Icon } from "@iconify/react";
import type { AccountStatus } from "../types";
import { api } from "../lib/ipc";
import { useT } from "../lib/i18n";

type Props = {
  account: AccountStatus | null;
  onChange: (account: AccountStatus) => void;
};

export function AccountSection({ account, onChange }: Props) {
  const all = useT();
  const t = all.sections.account;
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<{ tone: "ok" | "error" | "pending"; text: string } | null>(null);

  const signIn = async () => {
    setBusy(true);
    setStatus({ tone: "pending", text: t.waiting });
    try {
      onChange(await api.accountSignIn());
      setStatus({ tone: "ok", text: t.signedInOk });
    } catch (err) {
      setStatus({ tone: "error", text: String(err) });
    } finally {
      setBusy(false);
    }
  };

  const signOut = async () => {
    setBusy(true);
    try {
      onChange(await api.accountSignOut());
      setStatus({ tone: "ok", text: t.signedOutOk });
    } catch (err) {
      setStatus({ tone: "error", text: String(err) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="settings-pane__body settings-pane__body--prod">
      <header className="settings-pane__header">
        <div className="settings-pane__header-text">
          <h2 className="settings-pane__title">{all.settings.nav.account}</h2>
          <p className="settings-pane__subtitle">{t.subtitle}</p>
        </div>
      </header>
      <div className="settings-pane__database-block">
        <div className="settings-pane__detail-head">
          <div>
            <div className="settings-pane__detail-title" data-testid="account-state">
              {account?.signedIn ? t.signedInAs(account.login ?? "") : t.signedOut}
            </div>
            {account?.isAdmin ? (
              <span className="settings-pane__chip" data-tone="ok">
                <span className="settings-pane__chip-dot" data-active="true" />
                {t.superAdmin}
              </span>
            ) : null}
          </div>
          {account?.signedIn ? (
            <button type="button" className="settings-pane__btn" disabled={busy} onClick={() => void signOut()}>
              {t.signOut}
            </button>
          ) : (
            <button type="button" className="settings-pane__btn settings-pane__btn--primary" disabled={busy} onClick={() => void signIn()}>
              <Icon icon="mdi:github" width={16} /> {t.signIn}
            </button>
          )}
        </div>
        <p className="settings-pane__database-help">{t.storage}</p>
        {status ? <p className="settings-pane__status" data-tone={status.tone}>{status.text}</p> : null}
      </div>
    </div>
  );
}
