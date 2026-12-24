use super::*;

impl<M> Ui<M> {
    pub(super) fn place_text_caret(&mut self, id: NodeId, x: f32) {
        let Some(ControlEntry {
            kind: ControlKind::TextInput { value, .. },
            disabled: false,
            ..
        }) = self.controls.get(&id)
        else {
            return;
        };
        let Some(hit) = self.hit_of(id) else {
            return;
        };
        let caret = widgets::caret_index(value, hit.rect, x).min(value.chars().count());
        self.text_cursors.insert(
            id,
            TextCursor {
                caret,
                selected_all: false,
            },
        );
    }

    #[cfg(feature = "text-area")]
    pub(super) fn move_area_pointer(&mut self, id: NodeId, x: f32, y: f32, dragging: bool) {
        let Some(value) = self.area_value(id) else {
            return;
        };
        if let Some(edit) = self.text_edits.get_mut(&id) {
            if dragging {
                edit.drag(&value, x, y);
            } else {
                edit.click(&value, x, y);
            }
        }
    }
}

impl<M: Clone> Ui<M> {
    pub(super) fn text_value(&self, id: NodeId) -> Option<String> {
        match self.controls.get(&id)?.kind {
            ControlKind::TextInput { ref value, .. } => Some(value.clone()),
            _ => None,
        }
    }

    pub(super) fn set_text_value(&mut self, id: NodeId, value: String, caret: usize) {
        self.text_cursors.insert(
            id,
            TextCursor {
                caret,
                selected_all: false,
            },
        );
        self.emit_text_change(id, value);
    }

    pub(super) fn emit_text_change(&mut self, id: NodeId, value: String) {
        let Some(entry) = self.controls.get_mut(&id) else {
            return;
        };
        let (stored, on_change) = match &mut entry.kind {
            ControlKind::TextInput {
                value, on_change, ..
            } => (value, on_change),
            #[cfg(feature = "text-area")]
            ControlKind::TextArea { value, on_change } => (value, on_change),
            _ => return,
        };
        *stored = value.clone();
        self.events.push(UiEvent {
            id,
            key: entry.key.clone(),
            message: on_change(value),
        });
    }

    pub(super) fn insert_text(&mut self, id: NodeId, incoming: &str) {
        let filter = match &self.controls.get(&id).map(|entry| &entry.kind) {
            Some(ControlKind::TextInput { filter, .. }) => *filter,
            _ => return,
        };
        // A pasted colour replaces the whole swatch, regardless of caret position.
        if filter == TextFilter::HexColor && incoming.len() > 1 {
            let raw = incoming.trim();
            let hex = raw.strip_prefix('#').unwrap_or(raw);
            if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                return;
            }
            let value = match hex.len() {
                3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
                6 => hex.to_owned(),
                _ => return,
            };
            self.set_text_value(id, value.to_ascii_uppercase(), 6);
            return;
        }
        let incoming: Vec<char> = incoming.chars().filter(|ch| filter.accepts(*ch)).collect();
        if incoming.is_empty() {
            return;
        }
        let Some(current) = self.text_value(id) else {
            return;
        };
        if self
            .text_cursors
            .get(&id)
            .is_some_and(|cursor| cursor.selected_all)
        {
            let len = incoming.len();
            self.set_text_value(id, incoming.into_iter().collect(), len);
            return;
        }
        if filter == TextFilter::HexColor && current.len() >= 6 {
            return;
        }
        let mut chars: Vec<char> = current.chars().collect();
        let len = chars.len();
        let mut caret = self
            .text_cursors
            .get(&id)
            .map_or(len, |cursor| cursor.caret.min(len));
        for ch in incoming {
            chars.insert(caret, ch);
            caret += 1;
        }
        let value: String = chars.into_iter().collect();
        self.set_text_value(id, value, caret);
    }

    /// Insert a character from WM_CHAR or an IME into the focused runtime
    /// input. Returns false when focus is not an editable runtime field.
    pub fn insert_char(&mut self, ch: char) -> bool {
        let Some(id) = self.focus else {
            return false;
        };
        let filter = match self
            .controls
            .get(&id)
            .map(|entry| (&entry.kind, entry.disabled))
        {
            Some((ControlKind::TextInput { filter, .. }, false)) => *filter,
            #[cfg(feature = "text-area")]
            Some((ControlKind::TextArea { .. }, false)) => {
                let Some(mut value) = self.area_value(id) else {
                    return true;
                };
                if let Some(edit) = self.text_edits.get_mut(&id) {
                    let before = value.clone();
                    edit.insert(&mut value, ch);
                    if value != before {
                        self.emit_text_change(id, value);
                    }
                }
                return true;
            }
            _ => return false,
        };
        if filter.accepts(ch) {
            self.insert_text(id, &ch.to_string());
        }
        true
    }

    /// Editable fields render transient IME text without changing the model.
    pub fn inline_ime(&self) -> bool {
        self.has_text_focus()
    }

    pub fn ime_preedit(&mut self, text: &str, cursor: usize) -> bool {
        self.preedit = self
            .focus
            .filter(|_| self.inline_ime())
            .and_then(|id| (!text.is_empty()).then(|| (id, text.to_owned(), cursor)));
        true
    }

    pub fn ime_commit(&mut self, text: &str) -> bool {
        self.preedit = None;
        if self.inline_ime() {
            if let Some(id) = self.focus {
                #[cfg(feature = "text-area")]
                if let Some(mut value) = self.area_value(id) {
                    if let Some(edit) = self.text_edits.get_mut(&id) {
                        let before = value.clone();
                        edit.insert_text(&mut value, text);
                        if value != before {
                            self.emit_text_change(id, value);
                        }
                    }
                    return true;
                }
                self.insert_text(id, text);
            }
        }
        true
    }

    pub(super) fn edit_text_key(&mut self, id: NodeId, vk: u16, _shift: bool, ctrl: bool) -> bool {
        #[cfg(feature = "text-area")]
        if matches!(
            self.controls.get(&id),
            Some(ControlEntry {
                kind: ControlKind::TextArea { .. },
                disabled: false,
                ..
            })
        ) {
            let Some(mut value) = self.area_value(id) else {
                return true;
            };
            let Some(edit) = self.text_edits.get_mut(&id) else {
                return true;
            };
            let before = value.clone();
            let handled = edit.key(&mut value, vk, _shift, ctrl);
            if handled && value != before {
                self.emit_text_change(id, value);
            }
            return handled;
        }
        let editable = matches!(
            self.controls.get(&id),
            Some(ControlEntry {
                kind: ControlKind::TextInput { .. },
                disabled: false,
                ..
            })
        );
        if !editable {
            return false;
        }
        if ctrl {
            match vk {
                0x41 => {
                    let caret = self.text_value(id).map_or(0, |value| value.chars().count());
                    self.text_cursors.insert(
                        id,
                        TextCursor {
                            caret,
                            selected_all: caret > 0,
                        },
                    );
                    return true;
                }
                0x43 => {
                    if self
                        .text_cursors
                        .get(&id)
                        .is_some_and(|cursor| cursor.selected_all)
                    {
                        if let Some(value) = self.text_value(id) {
                            let _copied = crate::clipboard::copy(&value);
                        }
                    }
                    return true;
                }
                0x56 => {
                    if let Some(text) = crate::clipboard::text() {
                        self.insert_text(id, &text);
                    }
                    return true;
                }
                _ => {}
            }
        }
        const BACK: u16 = 0x08;
        const DELETE: u16 = 0x2E;
        const LEFT: u16 = 0x25;
        const RIGHT: u16 = 0x27;
        const HOME: u16 = 0x24;
        const END: u16 = 0x23;
        if matches!(vk, BACK | DELETE) {
            if self
                .text_cursors
                .get(&id)
                .is_some_and(|cursor| cursor.selected_all)
            {
                self.set_text_value(id, String::new(), 0);
                return true;
            }
            let Some(value) = self.text_value(id) else {
                return false;
            };
            let mut chars: Vec<char> = value.chars().collect();
            let caret = self
                .text_cursors
                .get(&id)
                .map_or(chars.len(), |cursor| cursor.caret.min(chars.len()));
            let remove = match vk {
                BACK if caret > 0 => Some(caret - 1),
                DELETE if caret < chars.len() => Some(caret),
                _ => None,
            };
            if let Some(index) = remove {
                chars.remove(index);
                let next: String = chars.into_iter().collect();
                self.set_text_value(id, next, index);
            }
            return true;
        }
        if matches!(vk, LEFT | RIGHT | HOME | END) {
            let len = self.text_value(id).map_or(0, |value| value.chars().count());
            let cursor = self.text_cursors.entry(id).or_insert(TextCursor {
                caret: len,
                selected_all: false,
            });
            if cursor.selected_all && vk == LEFT {
                cursor.caret = 0;
            }
            cursor.selected_all = false;
            cursor.caret = cursor.caret.min(len);
            cursor.caret = match vk {
                LEFT => cursor.caret.saturating_sub(1),
                RIGHT => cursor.caret.saturating_add(1).min(len),
                HOME => 0,
                _ => len,
            };
            return true;
        }
        false
    }
}

pub(super) fn preedit_preview(
    value: &str,
    caret: usize,
    selected_all: bool,
    text: &str,
    cursor: usize,
) -> (String, usize) {
    let mut chars: Vec<char> = if selected_all {
        Vec::new()
    } else {
        value.chars().collect()
    };
    let start = if selected_all {
        0
    } else {
        caret.min(chars.len())
    };
    chars.splice(start..start, text.chars());
    (
        chars.into_iter().collect(),
        start + cursor.min(text.chars().count()),
    )
}
