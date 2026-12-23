/** The jobs with an example: the ids of their packs of methods (`examples.rs`). */
export const JOBS = ["teaching", "coaching", "administration"] as const;
export type Job = (typeof JOBS)[number];
/** The character of each job. */
export const JOB_FACE = {
  teaching: { seed: "corail", tone: "rose" },
  coaching: { seed: "plume", tone: "blue" },
  administration: { seed: "olive", tone: "coral" },
} as const satisfies Record<Job, unknown>;

type Request = { title: string; result: string; text: string };

export const START_TEXT = {
  fr: {
    choice: {
      title: "Que faire avec Claake ?",
      hint: "On peut changer à tout moment, en haut de la fenêtre.",
      taff: "Travailler sur mes documents",
      taffHint: "Cours, courriers, tableaux, diaporamas. Rien de technique.",
      code: "Programmer",
      codeHint: "Des agents qui écrivent et vérifient du code.",
    },
    hello: "Bonjour, je suis Claaky",
    helloHint: "Je prépare tes documents, tes tableaux et tes diaporamas. Pour réfléchir, je me sers de l'abonnement d'IA que tu as déjà.",
    account: {
      title: "D'abord, ton abonnement",
      subtitle: "Choisis celui que tu as déjà : un seul suffit. Une page s'ouvre pour te connecter.",
      claude: "Avec ton abonnement Claude.",
      chatgpt: "Avec ton abonnement ChatGPT.",
      gemini: "Avec ton compte Google.",
      others: "Tes documents restent sur ton ordinateur. Seul ce que je lis pour te répondre passe par ce service.",
    },
    jobTitle: "Ton premier résultat",
    jobHint: "Choisis ton métier, puis une demande. J'ouvre un projet d'exemple, avec ses documents : tu n'as rien à préparer.",
    jobs: { teaching: "J'enseigne", coaching: "J'accompagne des clients", administration: "Je gère un secrétariat" } satisfies Record<Job, string>,
    requests: {
      teaching: [
        { title: "Un diaporama de cours", result: "Une présentation PowerPoint", text: "Fais un diaporama de six diapos pour présenter le texte à étudier à ma classe de 4e, avec des notes pour moi." },
        { title: "Comprendre les notes", result: "Un tableau et un graphique", text: "Regarde les notes du trimestre : donne-moi la moyenne de chaque élève et un graphique, et dis-moi qui a besoin d'aide, et sur quoi." },
        { title: "Un contrôle et son corrigé", result: "Deux documents Word", text: "Prépare un contrôle de 45 minutes sur le texte à étudier, noté sur 20, avec son corrigé." },
      ],
      coaching: [
        { title: "Préparer la séance", result: "Une page pour toi", text: "Lis le suivi de Camille et prépare notre prochaine séance : l'objectif, le déroulé et trois questions à lui poser." },
        { title: "Écrire un bilan", result: "Un document Word à envoyer", text: "Écris un bilan d'une page pour Camille, que je pourrai lui envoyer : ses progrès, ce qui reste à travailler, et la suite." },
        { title: "Faire le point", result: "Un tableau à jour", text: "Regarde mes clients et mes séances : qui dois-je relancer, et combien reste-t-il à encaisser ? Prépare-moi un tableau." },
      ],
      administration: [
        { title: "Remplir un courrier", result: "Un courrier Word, avec ta mise en page", text: "Remplis le modèle de courrier pour Mme Awa Diallo : il manque un justificatif de domicile à son dossier d'inscription." },
        { title: "Vérifier un tableau", result: "Un tableau Excel corrigé", text: "Vérifie le tableau des inscriptions : quelles lignes sont incomplètes ou en double ? Prépare une version corrigée, et dis-moi ce que tu as changé." },
        { title: "Préparer une réunion", result: "Un ordre du jour et quatre diapos", text: "Prépare la réunion de rentrée : un ordre du jour d'une page, et quatre diapos qui présentent les inscriptions par activité." },
      ],
    } satisfies Record<Job, Request[]>,
    preparing: "Je prépare l'exemple…",
    failed: "Impossible de préparer l'exemple. Réessaie, ou commence sans lui.",
    skip: "Commencer sans exemple",
    example: "Partir d'un exemple prêt",
  },
  en: {
    choice: {
      title: "What to do with Claake?",
      hint: "This can change at any time, at the top of the window.",
      taff: "Work on my documents",
      taffHint: "Lessons, letters, tables, slides. Nothing technical.",
      code: "Write code",
      codeHint: "Agents that write and check code.",
    },
    hello: "Hello, I am Claaky",
    helloHint: "I prepare your documents, your tables and your slides. To think, I use the AI subscription that you already have.",
    account: {
      title: "First, your subscription",
      subtitle: "Pick the one you already have: one is enough. A page opens to sign in.",
      claude: "With your Claude subscription.",
      chatgpt: "With your ChatGPT subscription.",
      gemini: "With your Google account.",
      others: "Your documents stay on your computer. Only what I read to answer you goes through this service.",
    },
    jobTitle: "Your first result",
    jobHint: "Pick your job, then a request. I open an example project with its documents: you have nothing to prepare.",
    jobs: { teaching: "I teach", coaching: "I coach clients", administration: "I run an office" } satisfies Record<Job, string>,
    requests: {
      teaching: [
        { title: "Slides for a lesson", result: "A PowerPoint presentation", text: "Make six slides to present the text to study to my class, with notes for me." },
        { title: "Understand the marks", result: "A table and a chart", text: "Look at the marks of the term: give me the average of each student and a chart, and tell me who needs help, and with what." },
        { title: "A test and its answers", result: "Two Word documents", text: "Prepare a 45-minute test on the text to study, marked out of 20, with its answers." },
      ],
      coaching: [
        { title: "Prepare the session", result: "One page for you", text: "Read the notes on Camille and prepare our next session: the goal, the steps, and three questions to ask her." },
        { title: "Write a review", result: "A Word document to send", text: "Write a one-page review for Camille that I can send her: her progress, what is left to work on, and what comes next." },
        { title: "Take stock", result: "An up-to-date table", text: "Look at my clients and my sessions: who should I contact, and how much is still to be paid? Prepare a table for me." },
      ],
      administration: [
        { title: "Fill in a letter", result: "A Word letter, with your layout", text: "Fill in the letter template for Ms Awa Diallo: her registration file lacks a proof of address." },
        { title: "Check a table", result: "A corrected Excel table", text: "Check the table of the registrations: which lines are incomplete or double? Prepare a corrected version, and tell me what you changed." },
        { title: "Prepare a meeting", result: "An agenda and four slides", text: "Prepare the first meeting of the year: a one-page agenda, and four slides that present the registrations by activity." },
      ],
    } satisfies Record<Job, Request[]>,
    preparing: "Preparing the example…",
    failed: "The example could not be prepared. Try again, or start without it.",
    skip: "Start without an example",
    example: "Start from a ready example",
  },
};
