import { setLanguage, useLanguage, type Language } from "../lib/i18n";

// Each language is named in itself, so anyone can find theirs.
const CHOICES: { value: Language; label: string }[] = [
  { value: "fr", label: "Français" },
  { value: "en", label: "English" },
];

export function LanguagePicker() {
  const language = useLanguage();
  return (
    <div className="settings-pane__about-links" role="radiogroup" aria-label="Langue · Language">
      <span className="settings-pane__language-label">Langue · Language</span>
      {CHOICES.map((choice) => (
        <button
          key={choice.value}
          type="button"
          role="radio"
          aria-checked={language === choice.value}
          className="settings-pane__about-link"
          data-active={language === choice.value ? "true" : "false"}
          onClick={() => setLanguage(choice.value)}
        >
          {choice.label}
        </button>
      ))}
    </div>
  );
}
