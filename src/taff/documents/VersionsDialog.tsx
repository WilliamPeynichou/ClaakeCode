import { useCallback, useEffect, useState } from "react";
import { useLanguage } from "../../lib/i18n";
import { Dialog } from "../ui/Dialog";
import { useText } from "../useText";
import { documentsApi, type TaffDocument, type Version } from "./api";
import { formatDate, stem } from "./format";
import { DOCUMENTS_TEXT } from "./text";

type VersionsDialogProps = { spacePath: string; doc: TaffDocument; onRestored: () => void; onClose: () => void };

/** Earlier versions of a creation: look at one, or go back to it. */
export function VersionsDialog({ spacePath, doc, onRestored, onClose }: VersionsDialogProps) {
  const t = useText(DOCUMENTS_TEXT);
  const language = useLanguage();
  const [versions, setVersions] = useState<Version[]>([]);
  const [notice, setNotice] = useState<{ text: string; failed?: boolean } | null>(null);

  const load = useCallback(() => documentsApi.versions(spacePath, doc.path).then(setVersions), [spacePath, doc.path]);
  const attempt = (action: Promise<unknown>, failed: string, done?: string) =>
    action.then(() => setNotice(done ? { text: done } : null), (err) => {
      console.error(err);
      setNotice({ text: failed, failed: true });
    });
  useEffect(() => void attempt(load(), t.versionsFailed), [load]);

  const goBack = ({ atMs }: Version) => {
    const restored = documentsApi.restoreVersion(spacePath, doc.path, atMs).then(load).then(onRestored);
    return attempt(restored, t.goBackFailed, t.wentBack(formatDate(atMs, language)));
  };
  return (
    <Dialog title={t.versionsTitle(stem(doc.name))} onClose={onClose}>
      <p>{t.versionsHint}</p>
      <ul className="taff-cards taff-versions">
        {versions.map((version) => (
          <li key={version.atMs}>
            <span>{formatDate(version.atMs, language)}</span>
            <button type="button" className="taff-btn" onClick={() => void attempt(documentsApi.openVersion(spacePath, doc.path, version.atMs), t.openFailed)}>{t.look}</button>
            <button type="button" className="taff-btn" onClick={() => void goBack(version)}>{t.goBack}</button>
          </li>
        ))}
      </ul>
      {notice && <p role={notice.failed ? "alert" : "status"}>{notice.text}</p>}
      <div className="taff-dialog__actions">
        <button type="button" className="taff-btn taff-btn--main" onClick={onClose}>{t.done}</button>
      </div>
    </Dialog>
  );
}
