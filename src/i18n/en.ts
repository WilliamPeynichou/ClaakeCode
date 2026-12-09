import { app } from "./en/app";
import { chat } from "./en/chat";
import { common } from "./en/common";
import { ide } from "./en/ide";
import { settings } from "./en/settings";

/** English is the reference: French must provide exactly the same keys. */
export const en = { common, settings, chat, ide, app };

export type Messages = typeof en;
