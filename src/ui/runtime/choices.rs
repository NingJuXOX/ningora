//! Keyboard handling for grouped choices. The semantic tree already has
//! the exact parent IDs, sibling order and enabled state of the last layout.
use super::{AccessibilityRole as Role, NodeId, Ui};

impl<M: Clone> Ui<M> {
    pub(super) fn option_header(&self, id: NodeId) -> Option<NodeId> {
        let option = self
            .accessibility
            .iter()
            .find(|n| n.id == id && n.role == Role::Option)?;
        if let Some(pop) = &self.popover {
            if option.parent == Some(pop.content_id) {
                return Some(pop.anchor_id);
            }
        }
        self.accessibility
            .iter()
            .find(|n| {
                n.parent == option.parent
                    && n.enabled
                    && n.role == Role::Disclosure { expanded: true }
            })
            .map(|n| n.id)
    }

    pub(super) fn choice_key(&mut self, vk: u16) -> bool {
        const ESC: u16 = 0x1b;
        const LEFT: u16 = 0x25;
        const UP: u16 = 0x26;
        const DOWN: u16 = 0x28;
        let Some(current) = self
            .accessibility
            .iter()
            .find(|n| Some(n.id) == self.focus && n.enabled)
        else {
            return false;
        };
        let id = current.id;
        let auto_activate = matches!(current.role, Role::Tab | Role::Radio);
        let popover_content = self
            .popover
            .as_ref()
            .filter(|pop| pop.anchor_id == id)
            .map(|pop| pop.content_id);
        let target = match current.role {
            Role::Disclosure { expanded } => {
                if vk == ESC && expanded || matches!(vk, UP | DOWN) && !expanded {
                    self.activate(id);
                    return true;
                }
                if !matches!(vk, UP | DOWN) {
                    return false;
                }
                let option_parent = popover_content.or(current.parent);
                let mut options = self
                    .accessibility
                    .iter()
                    .filter(|n| n.parent == option_parent && n.enabled && n.role == Role::Option);
                options
                    .clone()
                    .find(|n| n.selected == Some(true))
                    .or_else(|| {
                        if vk == UP {
                            options.next_back()
                        } else {
                            options.next()
                        }
                    })
                    .map(|n| n.id)
            }
            Role::Option if vk == ESC => {
                let Some(header) = self.option_header(id) else {
                    return false;
                };
                self.reveal_focus(header);
                self.set_focus(Some(header));
                self.activate(header);
                return true;
            }
            Role::Tab | Role::Option | Role::Radio if vk != ESC => {
                let siblings: Vec<_> = self
                    .accessibility
                    .iter()
                    .filter(|n| n.parent == current.parent && n.enabled && n.role == current.role)
                    .map(|n| n.id)
                    .collect();
                let Some(i) = siblings.iter().position(|item| *item == id) else {
                    return false;
                };
                let count = siblings.len();
                let step = if matches!(vk, LEFT | UP) {
                    count - 1
                } else {
                    1
                };
                Some(siblings[(i + step) % count])
            }
            _ => None,
        };
        let Some(target) = target else {
            return false;
        };
        self.reveal_focus(target);
        self.set_focus(Some(target));
        if auto_activate && target != id {
            self.activate(target);
        }
        true
    }
}
