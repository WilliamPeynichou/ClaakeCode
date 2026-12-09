import { app } from "./en/app";
import { chat } from "./en/chat";
import { common } from "./en/common";
import { ide } from "./en/ide";
import { sections } from "./en/sections";
import { settings } from "./en/settings";
import { voice } from "./en/voice";

/** English is the reference: French must provide exactly the same keys. */
export const en = { common, settings, sections, chat, voice, ide, app };

export type Messages = typeof en;
