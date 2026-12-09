import type { Messages } from "./en";
import { app } from "./fr/app";
import { chat } from "./fr/chat";
import { common } from "./fr/common";
import { ide } from "./fr/ide";
import { sections } from "./fr/sections";
import { settings } from "./fr/settings";
import { voice } from "./fr/voice";

export const fr: Messages = { common, settings, sections, chat, voice, ide, app };
