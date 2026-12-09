import type { voice as en } from "../en/voice";

export const voice: typeof en = {
  phase: {
    starting: "Préparation du micro…",
    listening: "À l'écoute",
    muted: "En pause · texte conservé, cliquez de nouveau sur le micro pour reprendre",
    hearing: "Je vous entends…",
    transcribing: "Transcription…",
    speaking: "Lecture de la synthèse",
  },
  downloadingModel: (percent: number) => `Téléchargement du modèle vocal… ${percent} %`,
  confirmModelDownload: (mb: number) =>
    `Le mode vocal fonctionne en local et doit télécharger une fois le modèle de reconnaissance (environ ${mb} Mo). Le télécharger maintenant ?`,
  dictationOff: "La Dictée de macOS est désactivée : la reconnaissance vocale locale ne peut pas démarrer.",
  enableDictation: "Activer la Dictée",
  useAppleServers: "Utiliser les serveurs Apple",
  keepWhisper: "Garder Whisper (plus lent)",
  appleServersPrivacy: "Avec les serveurs Apple, votre voix est envoyée à Apple pour être transcrite.",
  meterHint: "Seule la voix au premier plan (en couleur) est transcrite",
  stopReading: "Arrêter la lecture",
  stopReadingShortcut: "Arrêter la lecture (Échap)",
  exitVoice: "Quitter le mode vocal",
  close: "Fermer",
  enableVoice: "Activer le mode vocal",
  resume: "Reprendre (⌘⇧M)",
  pause: "Pause (⌘⇧M)",
  unmuteAgent: "Remettre la voix de l'agent",
  muteAgent: "Couper la voix de l'agent",
  summary: "Synthèse",
  replaySummary: "Rejouer la synthèse",
  nothingHeard: "Je n'ai rien compris : parlez plus près du micro ou plus fort.",
  speechDenied:
    "Reconnaissance vocale refusée : autorisez Claake Code dans Réglages Système › Confidentialité et sécurité › Reconnaissance vocale.",
  speechUnavailable: "La reconnaissance vocale de macOS n'est pas disponible pour le moment.",
  micDenied:
    "Micro refusé : autorisez l'accès dans Réglages Système › Confidentialité et sécurité › Micro, puis réessayez.",
  noMic: "Aucun micro détecté.",
  micBusy: "Le micro est déjà utilisé par une autre app.",
  micUnavailable: "Le micro n'est pas disponible dans cette fenêtre.",
};
