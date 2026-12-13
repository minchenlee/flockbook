//! GitHub Copilot CLI (`~/.copilot/session-state/<id>/events.jsonl`).

use crate::util::json::Obj;

use super::ConversationParser;

pub fn is_copilot(_o: &Obj) -> bool {
    false
}

impl ConversationParser {
    pub(super) fn feed_copilot(&mut self, _o: &Obj, _offset: Option<u64>) {}
}
