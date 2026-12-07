// Rules of the "My characters" section (online sync), the same as the
// backend checks (`removable` in online_sync/worker.rs). Pure, see the test.
import { t } from "./i18n";
import type { LinkedCharacter } from "./types";

/** null if the character may be removed, else the reason. */
export function canRemove(list: LinkedCharacter[], c: LinkedCharacter): string | null {
  if (c.main) return t.onlineSync.alts.mainNotRemovable;
  if (c.status === "confirmed" && list.filter((x) => x.status === "confirmed").length <= 1) return t.onlineSync.alts.lastNotRemovable;
  return null;
}
