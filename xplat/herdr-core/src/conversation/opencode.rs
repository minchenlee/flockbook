//! OpenCode mirror lines (`<cache>/opencode/<sid>.<gen>.jsonl`). Each line carries `"oc": 1` and `"k"`
//! (`user`, `text`, `tool`, `result`, `status`), written by `flockbook-modfeed`.

use crate::util::json::Obj;

use super::ConversationParser;

pub fn is_opencode(_o: &Obj) -> bool {
    false
}

impl ConversationParser {
    pub(super) fn feed_opencode(&mut self, _o: &Obj) {}
}
